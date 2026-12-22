// SPDX-License-Identifier: GPL-3.0-or-later
// cfa4-usd-import: the U2 worker. One command per process, JSON on stdout, nothing else (the shape of workers/usd-probe).
//   import <file>   -> a `cfa4_model3d::Scene3d` as JSON (format "usd"): hierarchy, local transforms, meshes (counts and
//                      bounds only, never the geometry), cameras, one animation entry for the stage's time range,
//                      the files the stage needs, and a list of everything it did not carry over.
// Every failure is {"error":"..."} on stdout and exit code 2; the host treats a crash as an error too.
// Nothing is written, no network is used, the geometry never leaves this process (U2-A2, U2-A3: CPU only).
#include <pxr/pxr.h>
#include <pxr/base/gf/matrix4d.h>
#include <pxr/base/gf/range3f.h>
#include <pxr/base/gf/vec2f.h>
#include <pxr/base/gf/vec3f.h>
#include <pxr/base/tf/diagnostic.h>
#include <pxr/base/tf/errorMark.h>
#include <pxr/base/tf/pathUtils.h>
#include <pxr/base/tf/token.h>
#include <pxr/base/vt/array.h>
#include <pxr/usd/sdf/assetPath.h>
#include <pxr/usd/sdf/layer.h>
#include <pxr/usd/usd/prim.h>
#include <pxr/usd/usd/primRange.h>
#include <pxr/usd/usd/stage.h>
#include <pxr/usd/usdGeom/camera.h>
#include <pxr/usd/usdGeom/mesh.h>
#include <pxr/usd/usdGeom/metrics.h>
#include <pxr/usd/usdGeom/xformable.h>
#include <pxr/usd/usdUtils/dependencies.h>
#include <sys/resource.h>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <iostream>
#include <map>
#include <set>
#include <sstream>
#include <string>
#include <vector>

PXR_NAMESPACE_USING_DIRECTIVE

// Limits (docs/rules/never-crash.md §0.5): the traversal stops, and says so, past these. kMaxItems matches the host
// (`cfa4_model3d::Limits::max_items`), so a file the worker accepts the host accepts too.
static const size_t kMaxPrims = 1000000;
static const size_t kMaxDepth = 512;
static const size_t kMaxItems = 100000;
static const size_t kMaxCodes = 64;

static std::string esc(const std::string& s) {
    std::string o;
    size_t n = 0;
    for (unsigned char c : s) {
        if (++n > 400) { o += "..."; break; }  // a file can embed its own bytes in a message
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

// A hostile file can ask for absurd allocations: cap the address space (CFA4_USD_MEM_LIMIT_MB, default 4096).
static void limitMemory() {
    long mb = 4096;
    if (const char* e = std::getenv("CFA4_USD_MEM_LIMIT_MB")) mb = std::atol(e);
    if (mb <= 0) return;
    struct rlimit rl;
    rl.rlim_cur = rl.rlim_max = (rlim_t)mb * 1024 * 1024;
    setrlimit(RLIMIT_AS, &rl);
}

static bool nonFinite = false;
// JSON has no NaN or infinity: a value that is not finite becomes 0 and the import says so.
static std::string num(double v) {
    if (!std::isfinite(v)) { nonFinite = true; return "0"; }
    char b[40];
    std::snprintf(b, sizeof b, "%.17g", v);
    return b;
}

struct Item { std::string code, detail; };
static std::vector<Item> unsupported;
static std::set<std::string> seenCodes;
static void note(const std::string& code, const std::string& detail) {
    if (seenCodes.size() >= kMaxCodes || !seenCodes.insert(code).second) return;
    unsupported.push_back({code, detail});
}

static std::string dirOf(const std::string& p) {
    const size_t i = p.find_last_of('/');
    return i == std::string::npos ? std::string(".") : p.substr(0, i);
}

// A dependency as a path relative to the file's folder when it lives there; anything else stays as it is and the host
// reports that it leaves the folder.
static std::string relativeTo(const std::string& dir, const std::string& p) {
    const std::string pre = dir + "/";
    return p.compare(0, pre.size(), pre) == 0 ? p.substr(pre.size()) : p;
}

static bool known(const std::string& t) {
    static const std::set<std::string> k = {"", "Xform", "Scope", "Mesh", "Camera", "Material", "Shader", "NodeGraph",
                                            "GeomSubset", "Cube", "Sphere", "Cylinder", "Cone", "Capsule", "Plane"};
    return k.count(t) > 0;
}

static std::string importScene(const std::string& path) {
    TfErrorMark mark;
    UsdStageRefPtr stage = UsdStage::Open(path, UsdStage::LoadAll);
    if (!stage) throw std::runtime_error("cannot open the stage");
    if (!mark.IsClean()) {
        std::string msg;
        for (auto it = mark.GetBegin(); it != mark.GetEnd(); ++it) { msg = it->GetCommentary(); break; }
        throw std::runtime_error(msg.empty() ? "USD reported an error" : msg);
    }
    const std::string dir = dirOf(path);

    if (UsdGeomGetStageUpAxis(stage) != UsdGeomTokens->y)
        note("usd.up_axis", "the stage is Z-up; transforms are kept as authored, not rotated to Y-up");
    const double mpu = UsdGeomGetStageMetersPerUnit(stage);
    if (std::fabs(mpu - 1.0) > 1e-9)
        note("usd.units", "the stage unit is " + num(mpu) + " m; lengths are kept as authored, not converted to metres");

    std::ostringstream nodes, meshes, cameras;
    size_t nodeCount = 0, meshCount = 0, cameraCount = 0, materials = 0, animated = 0, prims = 0;
    std::vector<std::pair<size_t, long>> stack;  // (path depth, node index) of the open ancestors that are nodes
    UsdPrimRange range = UsdPrimRange::Stage(stage);
    for (auto it = range.begin(); it != range.end(); ++it) {
        const UsdPrim prim = *it;
        const size_t depth = prim.GetPath().GetPathElementCount();
        if (++prims >= kMaxPrims || depth >= kMaxDepth) {
            note("usd.truncated", "the stage is larger or deeper than the importer's limit; the rest was not read");
            break;
        }
        if (prim.IsInstance()) note("usd.instancing", "instanceable prims are read once; their instances are not expanded");
        const std::string type = prim.GetTypeName().GetString();
        if (type == "Material") ++materials;
        if (type.find("Light") != std::string::npos) note("usd.light", "lights are not imported");
        else if (!known(type)) note("usd.prim." + type, "prims of type " + type + " are not imported");
        if (prim.HasVariantSets()) note("usd.variants", "variant selections are read as authored; other variants are not listed");

        UsdGeomXformable xf(prim);
        if (!xf) continue;
        while (!stack.empty() && stack.back().first >= depth) stack.pop_back();
        if (nodeCount >= kMaxItems) { note("usd.truncated", "more nodes than the importer's limit; the rest was not read"); break; }
        GfMatrix4d m(1.0);
        bool resets = false;
        xf.GetLocalTransformation(&m, &resets, UsdTimeCode::Default());
        if (resets) note("usd.reset_xform_stack", "a prim resets its parent's transform; it is kept as authored, not rebased");
        if (xf.TransformMightBeTimeVarying()) ++animated;

        long meshIdx = -1, camIdx = -1;
        if (UsdGeomMesh mesh = UsdGeomMesh(prim)) {
            VtVec3fArray pts;
            VtIntArray counts;
            mesh.GetPointsAttr().Get(&pts, UsdTimeCode::Default());
            mesh.GetFaceVertexCountsAttr().Get(&counts, UsdTimeCode::Default());
            unsigned long long tris = 0;
            for (int c : counts) if (c > 2) tris += (unsigned long long)(c - 2);
            GfVec3f lo(0), hi(0);
            bool have = false;
            for (const GfVec3f& p : pts) {
                if (!std::isfinite(p[0]) || !std::isfinite(p[1]) || !std::isfinite(p[2])) { nonFinite = true; continue; }
                if (!have) { lo = hi = p; have = true; continue; }
                for (int k = 0; k < 3; ++k) { if (p[k] < lo[k]) lo[k] = p[k]; if (p[k] > hi[k]) hi[k] = p[k]; }
            }
            if (mesh.GetPointsAttr().GetNumTimeSamples() > 1) note("usd.deforming_mesh", "mesh points change over time; only the default time is read");
            if (meshCount < kMaxItems) {
                meshIdx = (long)meshCount;
                meshes << (meshCount++ ? "," : "") << "{\"name\":\"" << esc(prim.GetName().GetString()) << "\",\"vertices\":" << pts.size()
                       << ",\"triangles\":" << tris << ",\"bounds\":";
                if (have) meshes << "[[" << num(lo[0]) << "," << num(lo[1]) << "," << num(lo[2]) << "],[" << num(hi[0]) << "," << num(hi[1]) << "," << num(hi[2]) << "]]";
                else meshes << "null";
                meshes << "}";
            }
        } else if (UsdGeomCamera cam = UsdGeomCamera(prim)) {
            if (cameraCount < kMaxItems) {
                float focal = 50, ha = 20.955f, va = 15.2908f;
                GfVec2f clip(1, 1000000);
                TfToken proj;
                cam.GetFocalLengthAttr().Get(&focal);
                cam.GetHorizontalApertureAttr().Get(&ha);
                cam.GetVerticalApertureAttr().Get(&va);
                cam.GetClippingRangeAttr().Get(&clip);
                cam.GetProjectionAttr().Get(&proj);
                camIdx = (long)cameraCount;
                cameras << (cameraCount++ ? "," : "") << "{\"name\":\"" << esc(prim.GetName().GetString()) << "\",\"projection\":";
                if (proj == UsdGeomTokens->orthographic) {
                    // USD measures orthographic apertures in tenths of a scene unit.
                    cameras << "{\"kind\":\"orthographic\",\"xmag\":" << num(ha * 0.05) << ",\"ymag\":" << num(va * 0.05) << ",\"znear\":" << num(clip[0]) << ",\"zfar\":" << num(clip[1]) << "}";
                } else {
                    const double yfov = focal > 0 ? 2.0 * std::atan((double)va / (2.0 * (double)focal)) : 0.0;
                    cameras << "{\"kind\":\"perspective\",\"yfov\":" << num(yfov) << ",\"aspect\":" << (va > 0 ? num((double)ha / (double)va) : "null")
                            << ",\"znear\":" << num(clip[0]) << ",\"zfar\":" << num(clip[1]) << "}";
                }
                cameras << "}";
            }
        }
        const double* a = m.GetArray();  // row-vector convention, row-major: the same 16 numbers as a column-major matrix
        nodes << (nodeCount ? "," : "") << "{\"name\":\"" << esc(prim.GetName().GetString()) << "\",\"parent\":"
              << (stack.empty() ? std::string("null") : std::to_string(stack.back().second)) << ",\"matrix\":[";
        for (int i = 0; i < 16; ++i) nodes << (i ? "," : "") << num(a[i]);
        nodes << "],\"mesh\":" << (meshIdx >= 0 ? std::to_string(meshIdx) : "null") << ",\"camera\":" << (camIdx >= 0 ? std::to_string(camIdx) : "null") << "}";
        stack.push_back({depth, (long)nodeCount});
        ++nodeCount;
    }

    std::ostringstream anims;
    size_t animCount = 0;
    if (stage->HasAuthoredTimeCodeRange() && animated > 0) {
        const double tcps = stage->GetTimeCodesPerSecond() > 0 ? stage->GetTimeCodesPerSecond() : 24.0;
        const double secs = (stage->GetEndTimeCode() - stage->GetStartTimeCode()) / tcps;
        anims << "{\"name\":\"stage\",\"channels\":" << animated << ",\"duration_secs\":" << num(secs > 0 ? secs : 0) << "}";
        animCount = 1;
    }

    // The files the stage needs: other layers, textures, and what could not be found.
    std::ostringstream deps;
    size_t depCount = 0;
    {
        std::vector<SdfLayerRefPtr> layers;
        std::vector<std::string> assets, unresolved;
        TfErrorMark depMark;
        UsdUtilsComputeAllDependencies(SdfAssetPath(path), &layers, &assets, &unresolved);
        std::set<std::string> seen;
        auto add = [&](const std::string& uri, bool missing) {
            if (depCount >= kMaxItems || !seen.insert(uri).second) return;
            deps << (depCount++ ? "," : "") << "{\"uri\":\"" << esc(uri) << "\",\"sha256\":null,\"missing\":" << (missing ? "true" : "false") << "}";
        };
        for (const SdfLayerRefPtr& l : layers) {
            const std::string id = l->GetRealPath();
            if (id.empty() || id == path || l->GetIdentifier().find('[') != std::string::npos) continue;  // the file itself, or inside a package
            add(relativeTo(dir, id), false);
        }
        for (const std::string& a : assets) if (!a.empty() && a.find('[') == std::string::npos) add(relativeTo(dir, a), false);
        for (const std::string& u : unresolved) if (!u.empty()) add(u, true);
        if (!unresolved.empty()) note("usd.unresolved_reference", std::to_string(unresolved.size()) + " reference(s) could not be resolved, e.g. " + unresolved[0]);
    }
    if (nonFinite) note("usd.non_finite", "a value was not a finite number and was read as 0");

    std::ostringstream o;
    o << "{\"format\":\"usd\",\"nodes\":[" << nodes.str() << "],\"meshes\":[" << meshes.str() << "],\"cameras\":[" << cameras.str()
      << "],\"animations\":[" << anims.str() << "],\"materials\":" << materials << ",\"dependencies\":[" << deps.str() << "],\"unsupported\":[";
    for (size_t i = 0; i < unsupported.size(); ++i)
        o << (i ? "," : "") << "{\"code\":\"" << esc(unsupported[i].code) << "\",\"detail\":\"" << esc(unsupported[i].detail) << "\"}";
    o << "]}";
    (void)animCount;
    return o.str();
}

int main(int argc, char** argv) {
    limitMemory();
    try {
        if (argc == 3 && !std::strcmp(argv[1], "import")) {
            std::cout << importScene(argv[2]) << "\n";
            return 0;
        }
        return fail("usage: import <file>");
    } catch (const std::bad_alloc&) {
        return fail("out of memory");
    } catch (const std::exception& e) {
        return fail(e.what());
    }
}
