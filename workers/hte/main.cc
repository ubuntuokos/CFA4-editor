// SPDX-License-Identifier: GPL-3.0-or-later
//
// cfa4-hte-worker: the supervised translation worker of CFA4's Hungarian Translation Engine
// (CFA4-HUNGARIAN-TRANSLATION-ENGINE-001, chapter N-2). CTranslate2 (built without MKL) translates;
// SentencePiece tokenizes. The Rust side is crates/hte/src/worker.rs, which documents the protocol:
// one JSON object per line on stdin, one JSON line back on stdout, strictly one at a time.
//
//   -> {"v":1,"id":7,"op":"translate","engine":"opus-mt-hu-en","source":"hu","target":"en","text":"Szia"}
//   <- {"v":1,"id":7,"ok":true,"text":"Hello"}
//   <- {"v":1,"id":7,"ok":false,"code":"model_missing","message":"the model is not installed"}
//   -> {"v":1,"id":8,"op":"ping"}                <- {"v":1,"id":8,"ok":true}
//
//   cfa4-hte-worker --model-dir DIR --engine ID --source hu --target en [--threads N] [--beam N]
//   cfa4-hte-worker --version
//
// DIR holds a CTranslate2 model (model.bin, config.json, shared_vocabulary.json) and the model's
// source.spm and target.spm. A model that cannot be loaded is not a crash: the worker stays up and
// answers every translate request with code "model_missing", so CFA4 shows a short reason and keeps
// running. Any exception becomes an error answer; the worker never aborts on bad input.
#include <ctranslate2/translator.h>
#include <sentencepiece_processor.h>

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <iostream>
#include <map>
#include <memory>
#include <string>
#include <vector>

namespace {

constexpr int kProtocolVersion = 1;
// A request line is the text (at most 64 KiB, worst case six bytes per byte once escaped) plus a header.
constexpr size_t kMaxLineBytes = 512 * 1024;
constexpr size_t kMaxTextBytes = 64 * 1024;
constexpr size_t kMaxDecodingLength = 512;

// ---- minimal JSON for the flat protocol objects (strings, numbers, booleans, null) -----------

struct Value {
  enum Kind { kString, kNumber, kBool, kNull } kind = kNull;
  std::string str;
  double num = 0;
  bool boolean = false;
};
using Object = std::map<std::string, Value>;

class Parser {
 public:
  explicit Parser(const std::string& s) : s_(s) {}

  bool parse(Object* out) {
    skip_ws();
    if (!eat('{')) return false;
    skip_ws();
    if (peek() == '}') return ++pos_, finish();
    for (;;) {
      skip_ws();
      std::string key;
      if (!string(&key)) return false;
      skip_ws();
      if (!eat(':')) return false;
      skip_ws();
      Value v;
      if (!value(&v)) return false;
      (*out)[key] = std::move(v);
      skip_ws();
      if (eat(',')) continue;
      if (eat('}')) return finish();
      return false;
    }
  }

 private:
  const std::string& s_;
  size_t pos_ = 0;

  int peek() const { return pos_ < s_.size() ? static_cast<unsigned char>(s_[pos_]) : -1; }
  bool eat(char c) {
    if (peek() == c) return ++pos_, true;
    return false;
  }
  void skip_ws() {
    while (pos_ < s_.size() && (s_[pos_] == ' ' || s_[pos_] == '\t' || s_[pos_] == '\r' || s_[pos_] == '\n')) ++pos_;
  }
  bool finish() {
    skip_ws();
    return pos_ == s_.size();
  }
  bool literal(const char* word) {
    size_t n = std::char_traits<char>::length(word);
    if (s_.compare(pos_, n, word) != 0) return false;
    pos_ += n;
    return true;
  }
  bool value(Value* v) {
    int c = peek();
    if (c == '"') {
      v->kind = Value::kString;
      return string(&v->str);
    }
    if (c == 't') return v->kind = Value::kBool, v->boolean = true, literal("true");
    if (c == 'f') return v->kind = Value::kBool, v->boolean = false, literal("false");
    if (c == 'n') return v->kind = Value::kNull, literal("null");
    if (c == '-' || (c >= '0' && c <= '9')) {
      size_t start = pos_;
      if (peek() == '-') ++pos_;
      while (pos_ < s_.size() && ((s_[pos_] >= '0' && s_[pos_] <= '9') || s_[pos_] == '.' || s_[pos_] == 'e' || s_[pos_] == 'E' || s_[pos_] == '+' || s_[pos_] == '-')) ++pos_;
      v->kind = Value::kNumber;
      char* end = nullptr;
      std::string tok = s_.substr(start, pos_ - start);
      v->num = std::strtod(tok.c_str(), &end);
      return end != nullptr && *end == '\0' && !tok.empty();
    }
    return false;  // nested objects and arrays are not part of the protocol
  }
  static void append_utf8(std::string* out, uint32_t cp) {
    if (cp < 0x80) {
      out->push_back(static_cast<char>(cp));
    } else if (cp < 0x800) {
      out->push_back(static_cast<char>(0xC0 | (cp >> 6)));
      out->push_back(static_cast<char>(0x80 | (cp & 0x3F)));
    } else if (cp < 0x10000) {
      out->push_back(static_cast<char>(0xE0 | (cp >> 12)));
      out->push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3F)));
      out->push_back(static_cast<char>(0x80 | (cp & 0x3F)));
    } else {
      out->push_back(static_cast<char>(0xF0 | (cp >> 18)));
      out->push_back(static_cast<char>(0x80 | ((cp >> 12) & 0x3F)));
      out->push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3F)));
      out->push_back(static_cast<char>(0x80 | (cp & 0x3F)));
    }
  }
  bool hex4(uint32_t* out) {
    if (pos_ + 4 > s_.size()) return false;
    uint32_t v = 0;
    for (int i = 0; i < 4; ++i) {
      char c = s_[pos_++];
      v <<= 4;
      if (c >= '0' && c <= '9') v |= static_cast<uint32_t>(c - '0');
      else if (c >= 'a' && c <= 'f') v |= static_cast<uint32_t>(c - 'a' + 10);
      else if (c >= 'A' && c <= 'F') v |= static_cast<uint32_t>(c - 'A' + 10);
      else return false;
    }
    *out = v;
    return true;
  }
  bool string(std::string* out) {
    if (!eat('"')) return false;
    out->clear();
    for (;;) {
      if (pos_ >= s_.size()) return false;
      unsigned char c = static_cast<unsigned char>(s_[pos_++]);
      if (c == '"') return true;
      if (c < 0x20) return false;
      if (c != '\\') {
        out->push_back(static_cast<char>(c));
        continue;
      }
      if (pos_ >= s_.size()) return false;
      char e = s_[pos_++];
      switch (e) {
        case '"': out->push_back('"'); break;
        case '\\': out->push_back('\\'); break;
        case '/': out->push_back('/'); break;
        case 'b': out->push_back('\b'); break;
        case 'f': out->push_back('\f'); break;
        case 'n': out->push_back('\n'); break;
        case 'r': out->push_back('\r'); break;
        case 't': out->push_back('\t'); break;
        case 'u': {
          uint32_t cp = 0;
          if (!hex4(&cp)) return false;
          if (cp >= 0xD800 && cp <= 0xDBFF) {  // a high surrogate needs its low one
            uint32_t lo = 0;
            if (!(pos_ + 1 < s_.size() && s_[pos_] == '\\' && s_[pos_ + 1] == 'u')) return false;
            pos_ += 2;
            if (!hex4(&lo) || lo < 0xDC00 || lo > 0xDFFF) return false;
            cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
          } else if (cp >= 0xDC00 && cp <= 0xDFFF) {
            return false;
          }
          append_utf8(out, cp);
          break;
        }
        default: return false;
      }
    }
  }
};

std::string json_escape(const std::string& s) {
  std::string out;
  out.reserve(s.size() + 2);
  out.push_back('"');
  for (unsigned char c : s) {
    switch (c) {
      case '"': out += "\\\""; break;
      case '\\': out += "\\\\"; break;
      case '\n': out += "\\n"; break;
      case '\r': out += "\\r"; break;
      case '\t': out += "\\t"; break;
      default:
        if (c < 0x20) {
          char buf[8];
          std::snprintf(buf, sizeof buf, "\\u%04x", c);
          out += buf;
        } else {
          out.push_back(static_cast<char>(c));
        }
    }
  }
  out.push_back('"');
  return out;
}

void reply_ok(uint64_t id, const std::string* text) {
  std::string line = "{\"v\":" + std::to_string(kProtocolVersion) + ",\"id\":" + std::to_string(id) + ",\"ok\":true";
  if (text != nullptr) line += ",\"text\":" + json_escape(*text);
  line += "}\n";
  std::fwrite(line.data(), 1, line.size(), stdout);
  std::fflush(stdout);
}

void reply_error(uint64_t id, const char* code, const std::string& message) {
  std::string line = "{\"v\":" + std::to_string(kProtocolVersion) + ",\"id\":" + std::to_string(id) + ",\"ok\":false,\"code\":" +
                     json_escape(code) + ",\"message\":" + json_escape(message) + "}\n";
  std::fwrite(line.data(), 1, line.size(), stdout);
  std::fflush(stdout);
}

// ---- the model ------------------------------------------------------------------------------

struct Model {
  std::unique_ptr<ctranslate2::Translator> translator;
  sentencepiece::SentencePieceProcessor source_spm;
  sentencepiece::SentencePieceProcessor target_spm;
  std::string error;  // why the model is not usable; empty when it is

  void load(const std::string& dir, size_t threads) {
    try {
      if (dir.empty()) {
        error = "the model is not installed";
        return;
      }
      if (!source_spm.Load(dir + "/source.spm").ok() || !target_spm.Load(dir + "/target.spm").ok()) {
        error = "the model's tokenizer files are missing";
        return;
      }
      ctranslate2::ReplicaPoolConfig config;
      config.num_threads_per_replica = threads;
      translator = std::make_unique<ctranslate2::Translator>(dir, ctranslate2::Device::CPU, ctranslate2::ComputeType::DEFAULT,
                                                             std::vector<int>{0}, false, config);
    } catch (const std::exception&) {
      translator.reset();
      error = "the model could not be loaded";
    }
  }

  // Translates line by line (the Marian models work on sentences); empty lines stay empty.
  bool translate(const std::string& text, size_t beam, std::string* out, std::string* why) {
    std::vector<std::string> lines;
    size_t start = 0;
    for (;;) {
      size_t nl = text.find('\n', start);
      lines.push_back(text.substr(start, nl == std::string::npos ? std::string::npos : nl - start));
      if (nl == std::string::npos) break;
      start = nl + 1;
    }
    std::vector<std::vector<std::string>> batch;
    std::vector<size_t> slot;  // the index in `lines` of each batch entry
    for (size_t i = 0; i < lines.size(); ++i) {
      if (lines[i].find_first_not_of(" \t\r") == std::string::npos) continue;
      std::vector<std::string> pieces;
      if (!source_spm.Encode(lines[i], &pieces).ok()) {
        *why = "the text could not be tokenized";
        return false;
      }
      pieces.push_back("</s>");
      batch.push_back(std::move(pieces));
      slot.push_back(i);
    }
    std::vector<std::string> done(lines.size());
    if (!batch.empty()) {
      ctranslate2::TranslationOptions options;
      options.beam_size = beam;
      options.max_decoding_length = kMaxDecodingLength;
      auto results = translator->translate_batch(batch, options);
      if (results.size() != batch.size()) {
        *why = "the translator returned too few results";
        return false;
      }
      for (size_t k = 0; k < results.size(); ++k) {
        if (results[k].hypotheses.empty()) continue;
        std::string line;
        if (!target_spm.Decode(results[k].hypotheses[0], &line).ok()) {
          *why = "the translation could not be decoded";
          return false;
        }
        done[slot[k]] = std::move(line);
      }
    }
    out->clear();
    for (size_t i = 0; i < done.size(); ++i) {
      if (i > 0) out->push_back('\n');
      *out += done[i];
    }
    return true;
  }
};

const Value* find(const Object& o, const char* key, Value::Kind kind) {
  auto it = o.find(key);
  return it != o.end() && it->second.kind == kind ? &it->second : nullptr;
}

}  // namespace

int main(int argc, char** argv) {
  std::string model_dir, engine, source, target;
  size_t threads = 0, beam = 4;
  for (int i = 1; i < argc; ++i) {
    std::string a = argv[i];
    auto next = [&](std::string* dst) {
      if (i + 1 < argc) *dst = argv[++i];
    };
    if (a == "--version") {
      std::printf("cfa4-hte-worker protocol %d, CTranslate2 %s\n", kProtocolVersion, CFA4_CT2_VERSION);
      return 0;
    } else if (a == "--model-dir") next(&model_dir);
    else if (a == "--engine") next(&engine);
    else if (a == "--source") next(&source);
    else if (a == "--target") next(&target);
    else if (a == "--threads" || a == "--beam") {
      std::string v;
      next(&v);
      char* end = nullptr;
      unsigned long n = std::strtoul(v.c_str(), &end, 10);
      if (v.empty() || *end != '\0' || n > 256) {
        std::fprintf(stderr, "bad %s\n", a.c_str());
        return 2;
      }
      (a == "--threads" ? threads : beam) = n;
    } else {
      std::fprintf(stderr, "unknown option %s\n", a.c_str());
      return 2;
    }
  }
  if (beam == 0) beam = 1;

  Model model;
  model.load(model_dir, threads);

  std::string line;
  for (;;) {
    line.clear();
    int c;
    bool too_long = false;
    while ((c = std::getchar()) != EOF && c != '\n') {
      if (line.size() < kMaxLineBytes) line.push_back(static_cast<char>(c));
      else too_long = true;
    }
    if (c == EOF && line.empty() && !too_long) break;
    try {
      Object req;
      if (too_long || !Parser(line).parse(&req)) {
        reply_error(0, "bad_request", "the request could not be read");
        if (c == EOF) break;
        continue;
      }
      const Value* idv = find(req, "id", Value::kNumber);
      const uint64_t id = idv != nullptr && idv->num >= 0 && idv->num < 9e15 ? static_cast<uint64_t>(idv->num) : 0;
      const Value* v = find(req, "v", Value::kNumber);
      const Value* op = find(req, "op", Value::kString);
      if (v == nullptr || static_cast<int>(v->num) != kProtocolVersion || op == nullptr || idv == nullptr) {
        reply_error(id, "bad_request", "the request has no valid version, id or op");
      } else if (op->str == "ping") {
        reply_ok(id, nullptr);
      } else if (op->str == "translate") {
        const Value* eng = find(req, "engine", Value::kString);
        const Value* src = find(req, "source", Value::kString);
        const Value* tgt = find(req, "target", Value::kString);
        const Value* txt = find(req, "text", Value::kString);
        if (eng == nullptr || src == nullptr || tgt == nullptr || txt == nullptr) {
          reply_error(id, "bad_request", "the translate request is incomplete");
        } else if (eng->str != engine) {
          reply_error(id, "wrong_engine", "this worker serves another engine");
        } else if (src->str != source || tgt->str != target) {
          reply_error(id, "unsupported_pair", "this model does not translate that language pair");
        } else if (txt->str.size() > kMaxTextBytes) {
          reply_error(id, "text_too_long", "the text is too long");
        } else if (!model.error.empty() || !model.translator) {
          reply_error(id, "model_missing", model.error.empty() ? "the model is not installed" : model.error);
        } else {
          std::string out, why;
          if (model.translate(txt->str, beam, &out, &why)) reply_ok(id, &out);
          else reply_error(id, "translate_failed", why);
        }
      } else {
        reply_error(id, "bad_request", "unknown operation");
      }
    } catch (const std::exception&) {
      reply_error(0, "translate_failed", "the translation failed");
    } catch (...) {
      reply_error(0, "translate_failed", "the translation failed");
    }
    if (c == EOF) break;
  }
  return 0;
}
