// cfa4-vdb-worker: one command per process, JSON on stdout, nothing else.
//   inspect <file>          -> {"grids":[...]}                       (N1-1)
//   copy <in> <out>         -> {"ok":true}  read, write (round trip) (N1-4)
//   read-tiles <vdb> <tiles> [max-bytes]   float / vec3 grids -> raw 8^3 blocks "CFXTILE1" (X2, crates/vdb volume.rs)
//   write-tiles <tiles> <vdb> [base.vdb]   raw blocks -> .vdb; base supplies transforms and the grids not in <tiles>
//   selftest-write-big <out> <n>  n^3 dense voxels (size tests)
//   selftest-write <out>    -> {"ok":true}  writes a small synthetic VDB for tests (no binary fixtures in the repo)
// Every failure is {"error":"..."} on stdout and exit code 2; the host treats a crash as an error too.
#include <openvdb/openvdb.h>
#include <openvdb/points/PointDataGrid.h>
#include <openvdb/util/logging.h>
#include <sys/resource.h>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <cstdint>
#include <map>
#include <vector>
#include <iostream>
#include <stdexcept>
#include <sstream>
#include <string>

static std::string esc(const std::string& s) {
    std::string o;
    size_t n = 0;
    for (unsigned char c : s) {
        if (++n > 400) { o += "..."; break; }  // OpenVDB can embed file bytes in a message
        if (c == '"' || c == '\\') { o += '\\'; o += (char)c; }
        else if (c < 0x20 || c >= 0x7f) { char b[8]; std::snprintf(b, sizeof b, "\\u%04x", c); o += b; }
        else o += (char)c;
    }
    return o;
}

static int fail(const std::string& m) {
    std::cout << "{\"error\":\"" << esc(m) << "\"}\n";
    return 2;
}

// Peak resident set of this process in KiB (VmHWM), 0 if unknown: the size tests (N1-2) read it back.
static long peakRssKb() {
    FILE* f = std::fopen("/proc/self/status", "r");
    if (!f) return 0;
    char line[256];
    long kb = 0;
    while (std::fgets(line, sizeof line, f))
        if (std::sscanf(line, "VmHWM: %ld kB", &kb) == 1) break;
    std::fclose(f);
    return kb;
}

static std::string inspect(const std::string& path) {
    openvdb::io::File file(path);
    file.setCopyMaxBytes(0);  // never copy the file for delayed loading: the confined worker has no temp directory
    file.open();
    openvdb::GridPtrVecPtr grids = file.getGrids();
    openvdb::MetaMap::Ptr fmeta = file.getMetadata();
    std::ostringstream o;
    o << "{\"grids\":[";
    bool first = true;
    for (const auto& g : *grids) {
        if (!first) o << ",";
        first = false;
        const openvdb::CoordBBox bb = g->evalActiveVoxelBoundingBox();
        const openvdb::Vec3d vs = g->voxelSize();
        o << "{\"name\":\"" << esc(g->getName()) << "\",\"type\":\"" << esc(g->valueType())
          << "\",\"gridClass\":\"" << esc(openvdb::GridBase::gridClassToString(g->getGridClass()))
          << "\",\"voxelSize\":[" << vs[0] << "," << vs[1] << "," << vs[2] << "]"
          << ",\"activeVoxels\":" << g->activeVoxelCount()
          << ",\"bbox\":{\"min\":[" << bb.min()[0] << "," << bb.min()[1] << "," << bb.min()[2]
          << "],\"max\":[" << bb.max()[0] << "," << bb.max()[1] << "," << bb.max()[2] << "]}"
          << ",\"isPoints\":" << (g->isType<openvdb::points::PointDataGrid>() ? "true" : "false")
          << ",\"meta\":{";
        bool fm = true;
        for (auto it = g->beginMeta(); it != g->endMeta(); ++it) {
            if (!fm) o << ",";
            fm = false;
            o << "\"" << esc(it->first) << "\":\"" << esc(it->second->str()) << "\"";
        }
        o << "}}";
    }
    o << "],\"fileMetaCount\":" << (fmeta ? fmeta->metaCount() : 0) << ",\"peakRssKb\":" << peakRssKb() << "}";
    file.close();
    return o.str();
}


// ---- raw tile exchange (X2): "CFXTILE1", u32 grids; per grid u16 name length, name, u8 comps (1|3), 3 x f32
// background, u32 blocks; per block 3 x i32 block index, 512 x comps x f32, voxel order z*64+y*8+x (little endian).
// A voxel is active in the written .vdb when it differs bitwise from the background; the active mask is not exchanged.
static const char kMagic[8] = {'C', 'F', 'X', 'T', 'I', 'L', 'E', '1'};
static const size_t kVox = 512;

static void putU32(std::string& o, uint32_t v) { o.append(reinterpret_cast<const char*>(&v), 4); }
static void putF32(std::string& o, float v) { o.append(reinterpret_cast<const char*>(&v), 4); }

template <typename GridT> struct Comps { static const int n = 1; };
template <> struct Comps<openvdb::Vec3SGrid> { static const int n = 3; };

static float comp(float v, int) { return v; }
static float comp(const openvdb::Vec3f& v, int c) { return v[c]; }

template <typename GridT>
static void appendGrid(std::string& o, const typename GridT::Ptr& g, uint64_t& total, uint64_t maxBytes) {
    const int c = Comps<GridT>::n;
    std::vector<const typename GridT::TreeType::LeafNodeType*> leaves;
    for (auto it = g->tree().cbeginLeaf(); it; ++it) leaves.push_back(it.getLeaf());
    total += (uint64_t)leaves.size() * (12 + kVox * c * 4);
    if (total > maxBytes) throw std::runtime_error("the active data is larger than the limit");
    const std::string name = g->getName().substr(0, 65535);
    o.push_back((char)(name.size() & 0xff));
    o.push_back((char)(name.size() >> 8));
    o += name;
    o.push_back((char)c);
    for (int k = 0; k < 3; ++k) putF32(o, k < c ? comp(g->background(), k) : 0.0f);
    putU32(o, (uint32_t)leaves.size());
    for (const auto* leaf : leaves) {
        const openvdb::Coord org = leaf->origin();
        for (int k = 0; k < 3; ++k) putU32(o, (uint32_t)(org[k] / 8));  // leaf origins are multiples of 8
        for (int z = 0; z < 8; ++z)
            for (int y = 0; y < 8; ++y)
                for (int x = 0; x < 8; ++x) {
                    const auto v = leaf->getValue(org + openvdb::Coord(x, y, z));
                    for (int k = 0; k < c; ++k) putF32(o, comp(v, k));
                }
    }
}

static std::string readTiles(const std::string& vdb, const std::string& out, uint64_t maxBytes) {
    openvdb::io::File file(vdb);
    file.setCopyMaxBytes(0);
    file.open();
    openvdb::GridPtrVecPtr grids = file.getGrids();
    std::string body;
    uint32_t count = 0;
    uint64_t total = 0;
    std::ostringstream skipped;
    bool firstSkip = true;
    for (const auto& g : *grids) {
        if (auto f = openvdb::gridPtrCast<openvdb::FloatGrid>(g)) {
            auto copy = f->deepCopy();
            copy->tree().voxelizeActiveTiles();
            appendGrid<openvdb::FloatGrid>(body, copy, total, maxBytes);
            ++count;
        } else if (auto v = openvdb::gridPtrCast<openvdb::Vec3SGrid>(g)) {
            auto copy = v->deepCopy();
            copy->tree().voxelizeActiveTiles();
            appendGrid<openvdb::Vec3SGrid>(body, copy, total, maxBytes);
            ++count;
        } else {
            if (!firstSkip) skipped << ",";
            firstSkip = false;
            skipped << "\"" << esc(g->getName()) << "\"";
        }
    }
    file.close();
    std::string o(kMagic, 8);
    putU32(o, count);
    o += body;
    FILE* f = std::fopen(out.c_str(), "wb");
    if (!f) throw std::runtime_error("cannot write the tile file");
    const bool ok = std::fwrite(o.data(), 1, o.size(), f) == o.size();
    if (std::fclose(f) != 0 || !ok) throw std::runtime_error("cannot write the tile file");
    std::ostringstream r;
    r << "{\"ok\":true,\"grids\":" << count << ",\"bytes\":" << o.size() << ",\"skipped\":[" << skipped.str() << "]}";
    return r.str();
}

struct Cursor {
    const unsigned char* p;
    size_t n;
    const unsigned char* take(size_t k) {
        if (k > n) throw std::runtime_error("tile file truncated");
        const unsigned char* r = p;
        p += k;
        n -= k;
        return r;
    }
    uint32_t u32() { uint32_t v; std::memcpy(&v, take(4), 4); return v; }
    float f32() { float v; std::memcpy(&v, take(4), 4); return v; }
};

static std::string writeTiles(const std::string& tiles, const std::string& out, const std::string& base) {
    FILE* f = std::fopen(tiles.c_str(), "rb");
    if (!f) throw std::runtime_error("cannot read the tile file");
    std::vector<unsigned char> buf;
    unsigned char chunk[65536];
    size_t got;
    while ((got = std::fread(chunk, 1, sizeof chunk, f)) > 0) buf.insert(buf.end(), chunk, chunk + got);
    std::fclose(f);
    Cursor c{buf.data(), buf.size()};
    if (std::memcmp(c.take(8), kMagic, 8) != 0) throw std::runtime_error("not a tile file");
    const uint32_t n = c.u32();
    if (n > 64) throw std::runtime_error("too many grids");
    openvdb::GridPtrVec outGrids;
    openvdb::MetaMap meta;
    openvdb::GridPtrVecPtr baseGrids;
    openvdb::math::Transform::Ptr fallback = openvdb::math::Transform::createLinearTransform(1.0);
    if (!base.empty()) {
        openvdb::io::File bf(base);
        bf.setCopyMaxBytes(0);
        bf.open();
        baseGrids = bf.getGrids();
        if (auto m = bf.getMetadata()) meta = *m;
        bf.close();
        if (!baseGrids->empty()) fallback = (*baseGrids)[0]->transform().copy();
    }
    std::vector<std::string> written;
    for (uint32_t gi = 0; gi < n; ++gi) {
        const unsigned char* l = c.take(2);
        const size_t len = (size_t)l[0] | ((size_t)l[1] << 8);
        const std::string name(reinterpret_cast<const char*>(c.take(len)), len);
        const int comps = c.take(1)[0];
        if (comps != 1 && comps != 3) throw std::runtime_error("components must be 1 or 3");
        float bg[3] = {c.f32(), c.f32(), c.f32()};
        const uint32_t blocks = c.u32();
        if ((uint64_t)blocks * (12 + kVox * comps * 4) > c.n) throw std::runtime_error("block count does not fit the data");
        openvdb::math::Transform::Ptr xf = fallback;
        if (baseGrids)
            for (const auto& bgrid : *baseGrids)
                if (bgrid->getName() == name) xf = bgrid->transform().copy();
        openvdb::GridBase::Ptr grid;
        auto fill = [&](auto g, auto makeValue) {
            g->setName(name);
            g->setTransform(xf);
            auto acc = g->getAccessor();
            for (uint32_t b = 0; b < blocks; ++b) {
                int32_t k[3];
                for (int i = 0; i < 3; ++i) k[i] = (int32_t)c.u32();
                const openvdb::Coord org(k[0] * 8, k[1] * 8, k[2] * 8);
                for (int z = 0; z < 8; ++z)
                    for (int y = 0; y < 8; ++y)
                        for (int x = 0; x < 8; ++x) {
                            float v[3] = {0, 0, 0};
                            for (int i = 0; i < comps; ++i) v[i] = c.f32();
                            bool same = true;
                            for (int i = 0; i < comps; ++i) same = same && std::memcmp(&v[i], &bg[i], 4) == 0;
                            if (!same) acc.setValue(org + openvdb::Coord(x, y, z), makeValue(v));
                        }
            }
            grid = g;
        };
        if (comps == 1)
            fill(openvdb::FloatGrid::create(bg[0]), [](const float* v) { return v[0]; });
        else
            fill(openvdb::Vec3SGrid::create(openvdb::Vec3f(bg[0], bg[1], bg[2])),
                 [](const float* v) { return openvdb::Vec3f(v[0], v[1], v[2]); });
        outGrids.push_back(grid);
        written.push_back(name);
    }
    if (c.n != 0) throw std::runtime_error("trailing bytes in the tile file");
    if (baseGrids)
        for (const auto& bgrid : *baseGrids) {
            bool replaced = false;
            for (const auto& w : written) replaced = replaced || w == bgrid->getName();
            if (!replaced) outGrids.push_back(bgrid);
        }
    openvdb::io::File file(out);
    file.write(outGrids, meta);
    file.close();
    return "{\"ok\":true}";
}

// A hostile file can ask for absurd allocations: cap the address space (CFA4_VDB_MEM_LIMIT_MB, default 4096) so
// the worker fails with std::bad_alloc, reported as an error, instead of starving the machine (N1-3).
static void limitMemory() {
    long mb = 4096;
    if (const char* e = std::getenv("CFA4_VDB_MEM_LIMIT_MB")) mb = std::atol(e);
    if (mb <= 0) return;
    struct rlimit rl;
    rl.rlim_cur = rl.rlim_max = (rlim_t)mb * 1024 * 1024;
    setrlimit(RLIMIT_AS, &rl);
}

int main(int argc, char** argv) {
    limitMemory();
    try {
        openvdb::initialize();
        // OpenVDB's logger writes warnings to stdout, which is the JSON channel: silence it.
#ifdef OPENVDB_USE_LOG4CPLUS
        openvdb::logging::setLevel(openvdb::logging::Level::Fatal);
#endif
        if (argc == 3 && !std::strcmp(argv[1], "inspect")) {
            std::cout << inspect(argv[2]) << "\n";
            return 0;
        }
        if (argc == 4 && !std::strcmp(argv[1], "copy")) {
            openvdb::io::File in(argv[2]);
            in.setCopyMaxBytes(0);
            in.open();
            openvdb::GridPtrVecPtr grids = in.getGrids();
            openvdb::MetaMap::Ptr meta = in.getMetadata();
            in.close();
            openvdb::io::File out(argv[3]);
            out.write(*grids, *meta);
            out.close();
            std::cout << "{\"ok\":true}\n";
            return 0;
        }
        if ((argc == 4 || argc == 5) && !std::strcmp(argv[1], "read-tiles")) {
            const uint64_t max = argc == 5 ? std::strtoull(argv[4], nullptr, 10) : (1ull << 30);
            std::cout << readTiles(argv[2], argv[3], max) << "\n";
            return 0;
        }
        if ((argc == 4 || argc == 5) && !std::strcmp(argv[1], "write-tiles")) {
            std::cout << writeTiles(argv[2], argv[3], argc == 5 ? argv[4] : "") << "\n";
            return 0;
        }
        if (argc == 3 && !std::strcmp(argv[1], "selftest-write")) {
            auto f = openvdb::FloatGrid::create(0.0f);
            f->setName("density");
            f->setTransform(openvdb::math::Transform::createLinearTransform(0.5));
            auto acc = f->getAccessor();
            for (int i = 0; i < 20; ++i)
                for (int j = 0; j < 20; ++j)
                    for (int k = 0; k < 20; ++k) acc.setValue(openvdb::Coord(i, j, k), float(i + j + k));
            auto v = openvdb::Vec3SGrid::create(openvdb::Vec3f(0));
            v->setName("vel");
            v->tree().setValue(openvdb::Coord(1, 2, 3), openvdb::Vec3f(1, 2, 3));
            openvdb::GridPtrVec gs{f, v};
            openvdb::io::File file(argv[2]);
            file.write(gs);
            file.close();
            std::cout << "{\"ok\":true}\n";
            return 0;
        }
        if (argc == 4 && !std::strcmp(argv[1], "selftest-write-big")) {
            // n^3 dense float voxels (n = 650 is about 1 GiB of active data), written leaf by leaf for the size tests
            const int n = std::atoi(argv[3]);
            if (n < 1 || n > 2000) return fail("n out of range");
            auto f = openvdb::FloatGrid::create(0.0f);
            f->setName("big");
            f->denseFill(openvdb::CoordBBox(openvdb::Coord(0), openvdb::Coord(n - 1)), 1.0f, true);
            // denseFill makes tiles when it can; touch every leaf so the data is really dense
            f->tree().voxelizeActiveTiles();
            openvdb::GridPtrVec gs{f};
            openvdb::io::File file(argv[2]);
            file.write(gs);
            file.close();
            std::cout << "{\"ok\":true}\n";
            return 0;
        }
        return fail("usage: inspect <file> | copy <in> <out> | selftest-write <out> | read-tiles <vdb> <tiles> [max-bytes] | write-tiles <tiles> <vdb> [base]");
    } catch (const std::exception& e) {
        return fail(e.what());
    } catch (...) {
        return fail("unknown error");
    }
}
