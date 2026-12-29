# SPDX-License-Identifier: GPL-3.0-or-later
# cfa4-hte-worker: the out-of-process translation worker of the Hungarian Translation Engine
# (CFA4-HUNGARIAN-TRANSLATION-ENGINE-001, chapter N-2). It links CTranslate2 built without MKL
# (scripts/dev/build-ctranslate2.sh) and the distribution's SentencePiece (libsentencepiece-dev).
#
#   cmake -S workers/hte -B target/hte-worker -DCMAKE_PREFIX_PATH=$PWD/target/ctranslate2
#   cmake --build target/hte-worker
cmake_minimum_required(VERSION 3.16)
project(cfa4-hte-worker LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
if(NOT CMAKE_BUILD_TYPE)
  set(CMAKE_BUILD_TYPE Release)
endif()

find_package(ctranslate2 CONFIG REQUIRED)
find_package(PkgConfig REQUIRED)
pkg_check_modules(SPM REQUIRED IMPORTED_TARGET sentencepiece)

add_executable(cfa4-hte-worker main.cc)
target_link_libraries(cfa4-hte-worker PRIVATE CTranslate2::ctranslate2 PkgConfig::SPM)
# the library is found next to the program in the package: opt/cfa4/ctranslate2/lib
set_target_properties(cfa4-hte-worker PROPERTIES
  BUILD_RPATH "${ctranslate2_DIR}/../.."
  INSTALL_RPATH "$ORIGIN/../lib")
target_compile_options(cfa4-hte-worker PRIVATE -Wall -Wextra)
target_compile_definitions(cfa4-hte-worker PRIVATE CFA4_CT2_VERSION="${ctranslate2_VERSION}")
install(TARGETS cfa4-hte-worker RUNTIME DESTINATION bin)
