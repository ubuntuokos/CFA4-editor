# SPDX-License-Identifier: GPL-3.0-or-later
# cfa4 texture worker: the pinned `nntc_encode` tool of NNTC (docs/plans/CFA4-TECH-INTEL-TSNC-001.md, chapter 16, P4-2).
# Optional: not part of `cargo` builds or CI. Nothing of NNTC is copied into this repository: this script fetches
# exactly one commit into a work directory, checks that the commit is the pinned one, builds the CPU-only `nntc_encode`
# and installs it with a licence bundle.
#
#   cmake -DCFA4_NNTC_PREFIX=$PWD/target/nntc-install -P workers/texture-nntc/build-nntc.cmake
#   export CFA4_NNTC=$PWD/target/nntc-install/bin/nntc_encode
#   cargo test -p cfa4-texture-nntc --release
#
# Options: -DCFA4_NNTC_WORK=<dir> (default: <prefix>/../nntc-work), -DCFA4_NNTC_JOBS=<n> (default 2).

cmake_minimum_required(VERSION 3.22)

# NNTC, pinned by commit (a tag can move; the repository has no tags).
set(CFA4_NNTC_COMMIT "8e1864079ce4a768b3347b0580d7e5d4cbc5a5fe")
set(CFA4_NNTC_URL "https://github.com/richgel999/nntc.git")

if(NOT CFA4_NNTC_PREFIX)
  message(FATAL_ERROR "set -DCFA4_NNTC_PREFIX=<install prefix>")
endif()
if(NOT CFA4_NNTC_WORK)
  set(CFA4_NNTC_WORK "${CFA4_NNTC_PREFIX}/../nntc-work")
endif()
if(NOT CFA4_NNTC_JOBS)
  set(CFA4_NNTC_JOBS 2)
endif()
get_filename_component(PREFIX "${CFA4_NNTC_PREFIX}" ABSOLUTE)
get_filename_component(WORK "${CFA4_NNTC_WORK}" ABSOLUTE)
set(SRC "${WORK}/src")
set(BLD "${WORK}/build")

function(run what)
  execute_process(COMMAND ${ARGN} RESULT_VARIABLE rc OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT rc EQUAL 0)
    message(FATAL_ERROR "${what} failed (${rc}):\n${out}\n${err}")
  endif()
  set(RUN_OUT "${out}" PARENT_SCOPE)
endfunction()

# 1. exactly the pinned commit, nothing else
file(REMOVE_RECURSE "${SRC}")
file(MAKE_DIRECTORY "${SRC}")
run("git init" git -C "${SRC}" init -q)
run("git remote" git -C "${SRC}" remote add origin "${CFA4_NNTC_URL}")
run("git fetch" git -C "${SRC}" fetch -q --depth 1 origin "${CFA4_NNTC_COMMIT}")
run("git checkout" git -C "${SRC}" checkout -q --detach "${CFA4_NNTC_COMMIT}")
run("git rev-parse" git -C "${SRC}" rev-parse HEAD)
string(STRIP "${RUN_OUT}" HEAD)
if(NOT HEAD STREQUAL CFA4_NNTC_COMMIT)
  message(FATAL_ERROR "the checked-out commit ${HEAD} is not the pinned ${CFA4_NNTC_COMMIT}")
endif()

# 2. the CPU backend only (plan 16.3 P4-2, R5.3: the CPU path is the base, CUDA would only be an accelerator and is not built);
#    a clean build every time. The viewers (Vulkan, GLFW) are not requested: only the encoder target is built.
file(REMOVE_RECURSE "${BLD}")
run("cmake configure" cmake -S "${SRC}" -B "${BLD}" -DCMAKE_BUILD_TYPE=Release -DCMAKE_CUDA_COMPILER=NOTFOUND)
run("cmake build" cmake --build "${BLD}" --target nntc_encode --parallel "${CFA4_NNTC_JOBS}")

# 3. install the tool
find_program(tool NAMES nntc_encode PATHS "${BLD}" "${BLD}/Release" NO_DEFAULT_PATH)
if(NOT tool)
  message(FATAL_ERROR "the build produced no nntc_encode executable")
endif()
file(MAKE_DIRECTORY "${PREFIX}/bin")
file(COPY "${tool}" DESTINATION "${PREFIX}/bin" FILE_PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE WORLD_READ WORLD_EXECUTE)

# 4. the licence bundle: the Apache-2.0 text and the notices of the third-party code that is compiled in
set(LIC "${PREFIX}/share/licenses/nntc")
file(MAKE_DIRECTORY "${LIC}")
file(COPY "${SRC}/LICENSE" DESTINATION "${LIC}")
file(COPY "${SRC}/PRIOR_ART_DISCLOSURE.md" DESTINATION "${LIC}")
file(WRITE "${LIC}/COMPONENTS.txt"
"NNTC (Richard Geldreich Jr., Apache-2.0)
source:  ${CFA4_NNTC_URL}
commit:  ${CFA4_NNTC_COMMIT}
options: CPU backend only (CMAKE_CUDA_COMPILER=NOTFOUND), target nntc_encode
third party compiled in: shared/json.h (sheredom, public domain / Unlicense), src/stb_image.h, src/stb_image_write.h, src/stb_image_resize2.h (Sean Barrett, public domain / MIT)
not built: the viewers (viewer/ incl. bcdec.h MIT/Unlicense, viewer_vk/, viewer_d3d12/), the CUDA backend, the tests

The corresponding source of every file in this bundle is the commit above; it is not copied into the CFA4 repository.
See workers/texture-nntc/README.md.
")
message(STATUS "installed ${PREFIX}/bin/nntc_encode (${CFA4_NNTC_COMMIT})")
