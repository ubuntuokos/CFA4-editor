# SPDX-License-Identifier: GPL-3.0-or-later
# cfa4 texture worker: the pinned `ktx` tool of KTX-Software (docs/plans/CFA4-TECH-INTEL-TSNC-001.md, chapter 14, P3a).
# Optional: not part of `cargo` builds or CI. Nothing of KTX-Software is copied into this repository: this script fetches
# exactly one commit into a work directory, checks that the commit is the pinned one, builds the `ktx` tool with the
# pinned options and installs it with a licence bundle.
#
#   cmake -DCFA4_KTX_PREFIX=$PWD/target/ktx-install -P workers/texture-ktx/build-ktx.cmake
#   export CFA4_KTX=$PWD/target/ktx-install/bin/ktx
#   cargo test -p cfa4-texture-host --release
#
# Options: -DCFA4_KTX_WORK=<dir> (default: <prefix>/../ktx-work), -DCFA4_KTX_JOBS=<n> (default 2).

cmake_minimum_required(VERSION 3.22)

# KTX-Software v4.4.2. The release is pinned by commit, not by tag (a tag can move).
set(CFA4_KTX_COMMIT "4d6fc70eaf62ad0558e63e8d97eb9766118327a6")
set(CFA4_KTX_URL "https://github.com/KhronosGroup/KTX-Software.git")
set(CFA4_KTX_VERSION "v4.4.2")

if(NOT CFA4_KTX_PREFIX)
  message(FATAL_ERROR "set -DCFA4_KTX_PREFIX=<install prefix>")
endif()
if(NOT CFA4_KTX_WORK)
  set(CFA4_KTX_WORK "${CFA4_KTX_PREFIX}/../ktx-work")
endif()
if(NOT CFA4_KTX_JOBS)
  set(CFA4_KTX_JOBS 2)
endif()
get_filename_component(PREFIX "${CFA4_KTX_PREFIX}" ABSOLUTE)
get_filename_component(WORK "${CFA4_KTX_WORK}" ABSOLUTE)
set(SRC "${WORK}/src")
set(BLD "${WORK}/build")

function(run what)
  execute_process(COMMAND ${ARGN} RESULT_VARIABLE rc OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT rc EQUAL 0)
    message(FATAL_ERROR "${what} failed (${rc}):\n${out}\n${err}")
  endif()
  set(RUN_OUT "${out}" PARENT_SCOPE)
endfunction()

# 1. exactly the pinned commit, nothing else (a shallow fetch of one commit; the tests-only submodule is not fetched)
# (a fresh source tree every run: the build writes generated version files into the tree, and a stale one would
# carry a wrong version string)
file(REMOVE_RECURSE "${SRC}")
file(MAKE_DIRECTORY "${SRC}")
run("git init" git -C "${SRC}" init -q)
run("git remote" git -C "${SRC}" remote add origin "${CFA4_KTX_URL}")
run("git fetch" git -C "${SRC}" fetch -q --depth 1 origin "${CFA4_KTX_COMMIT}")
run("git checkout" git -C "${SRC}" checkout -q --detach "${CFA4_KTX_COMMIT}")
run("git rev-parse" git -C "${SRC}" rev-parse HEAD)
string(STRIP "${RUN_OUT}" HEAD)
if(NOT HEAD STREQUAL CFA4_KTX_COMMIT)
  message(FATAL_ERROR "the checked-out commit ${HEAD} is not the pinned ${CFA4_KTX_COMMIT}")
endif()

# The tool reports its version from `git describe`: tag the verified commit locally (an annotated tag, as `git describe` needs; the commit, not a tag, is the pin).
run("git tag" git -C "${SRC}" -c user.name=cfa4 -c user.email=cfa4@localhost tag -f -a -m "${CFA4_KTX_VERSION}" "${CFA4_KTX_VERSION}" "${CFA4_KTX_COMMIT}")

# 2. the pinned options of the plan (14.1): the Ericsson-licensed etcdec.cxx is NOT compiled in, no GL or Vulkan
#    upload, no tests, no documentation; only the tools. RUNPATH `$ORIGIN/../lib` makes the install relocatable.
# a clean build every time: the version and the option set must come from this run
file(REMOVE_RECURSE "${BLD}")
run("cmake configure" cmake -S "${SRC}" -B "${BLD}" -DCMAKE_BUILD_TYPE=Release
  -DKTX_FEATURE_ETC_UNPACK=OFF -DKTX_FEATURE_GL_UPLOAD=OFF -DKTX_FEATURE_VK_UPLOAD=OFF
  -DKTX_FEATURE_TESTS=OFF -DKTX_FEATURE_DOC=OFF -DKTX_FEATURE_TOOLS=ON)
run("cmake build" cmake --build "${BLD}" --target ktxtools --parallel "${CFA4_KTX_JOBS}")

# 3. the proof that etcdec is not in: no object file of it in the build tree
file(GLOB_RECURSE etc_objects "${BLD}/*etcdec*")
if(etc_objects)
  message(FATAL_ERROR "etcdec was compiled in (KTX_FEATURE_ETC_UNPACK did not take effect): ${etc_objects}")
endif()

# 4. install: the tool and its library
find_program(tool NAMES ktx PATHS "${BLD}/Release" "${BLD}" NO_DEFAULT_PATH)
if(NOT tool)
  message(FATAL_ERROR "the build produced no ktx executable")
endif()
get_filename_component(tooldir "${tool}" DIRECTORY)
file(MAKE_DIRECTORY "${PREFIX}/bin" "${PREFIX}/lib")
file(COPY "${tool}" DESTINATION "${PREFIX}/bin" FILE_PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE WORLD_READ WORLD_EXECUTE)
file(GLOB libs "${tooldir}/libktx.so*")
if(NOT libs)
  file(GLOB_RECURSE libs "${BLD}/libktx.so*")
endif()
foreach(l IN LISTS libs)
  file(COPY "${l}" DESTINATION "${PREFIX}/lib")
endforeach()

# 5. the licence bundle: every licence text of the pinned tree that applies to what was built, and the component list
set(LIC "${PREFIX}/share/licenses/ktx")
file(MAKE_DIRECTORY "${LIC}")
foreach(f LICENSE.md NOTICE.md REUSE.toml)
  file(COPY "${SRC}/${f}" DESTINATION "${LIC}")
endforeach()
file(COPY "${SRC}/LICENSES" DESTINATION "${LIC}")
file(COPY "${SRC}/external/basisu/LICENSE" DESTINATION "${LIC}/basisu")
file(COPY "${SRC}/external/basisu/LICENSES" DESTINATION "${LIC}/basisu")
file(COPY "${SRC}/external/basisu/zstd/LICENSE" DESTINATION "${LIC}/basisu-zstd")
file(COPY "${SRC}/external/astc-encoder/LICENSE.txt" DESTINATION "${LIC}/astc-encoder")
file(COPY "${SRC}/external/fmt/LICENSE" DESTINATION "${LIC}/fmt")
file(WRITE "${LIC}/COMPONENTS.txt"
"KTX-Software ${CFA4_KTX_VERSION}
source:  ${CFA4_KTX_URL}
commit:  ${CFA4_KTX_COMMIT}
options: KTX_FEATURE_ETC_UNPACK=OFF KTX_FEATURE_GL_UPLOAD=OFF KTX_FEATURE_VK_UPLOAD=OFF KTX_FEATURE_TESTS=OFF KTX_FEATURE_DOC=OFF KTX_FEATURE_TOOLS=ON
not built: lib/etcdec.cxx and external/etcdec/etcdec.cxx (LicenseRef-ETCSLA, Ericsson), tests (CTS submodule), documentation

The corresponding source of every file in this bundle is the commit above; it is not copied into the CFA4 repository.
See workers/texture-ktx/README.md for the component and licence table.
")
message(STATUS "installed ${PREFIX}/bin/ktx (${CFA4_KTX_VERSION}, ${CFA4_KTX_COMMIT})")
