# cfa4-hte-worker

The out-of-process translation worker of the Hungarian Translation Engine
(`CFA4-HUNGARIAN-TRANSLATION-ENGINE-001`, in the CFA4-Plans repository). It links CTranslate2
built **without MKL** (`scripts/dev/build-ctranslate2.sh`, staged by
`packaging/linux/stage-ctranslate2.sh`) and the distribution's SentencePiece. The Rust side is
`crates/hte/src/worker.rs`, which supervises it (timeouts, restarts, disabling after repeated failures).

## Build

```sh
bash scripts/dev/build-ctranslate2.sh --yes          # once: target/ctranslate2
cmake -S workers/hte -B target/hte-worker -DCMAKE_PREFIX_PATH=$PWD/target/ctranslate2
cmake --build target/hte-worker
```

Build dependencies: `libsentencepiece-dev`, `libprotobuf-dev`, `libopenblas-dev`, `cmake`, `pkg-config`.
Run-time package dependencies: `libsentencepiece0`, `libopenblas0`, `libgomp1`.

## Run

```sh
cfa4-hte-worker --model-dir DIR --engine opus-mt-hu-en --source hu --target en [--threads N] [--beam N]
cfa4-hte-worker --version
```

`DIR` holds a CTranslate2 model (`model.bin`, `config.json`, `shared_vocabulary.json`) and the
model's `source.spm` and `target.spm`. The worker never downloads or ships models (R4.7): CFA4's
model manager places them there after the user's approval, with a pinned SHA-256.

## Protocol (version 1)

One JSON object per line on stdin, one JSON line back on stdout, one request at a time.

```
-> {"v":1,"id":7,"op":"translate","engine":"opus-mt-hu-en","source":"hu","target":"en","text":"Szia"}
<- {"v":1,"id":7,"ok":true,"text":"Hi"}
<- {"v":1,"id":7,"ok":false,"code":"model_missing","message":"the model is not installed"}
-> {"v":1,"id":8,"op":"ping"}
<- {"v":1,"id":8,"ok":true}
```

Error codes: `bad_request`, `wrong_engine`, `unsupported_pair`, `text_too_long` (over 64 KiB),
`model_missing`, `translate_failed`. A model that cannot be loaded is not a crash: the worker stays
up and answers `model_missing`. The text is translated line by line; empty lines stay empty.

Test: `python3 -m pytest workers/hte/test_worker.py` (skips when the worker is not built).
