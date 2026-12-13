# SPDX-License-Identifier: GPL-3.0-or-later
# cfa4-usd-import: the U2 worker (docs/plans/CFA4-OPENUSD-3D-001-1.1.md, U2-A1..A3). Reads one USD file (.usd .usda .usdc .usdz)
# and prints the scene as JSON in the shape of `cfa4_model3d::Scene3d`. Optional: not part of `cargo` builds or CI. It links the
# minimal OpenUSD core built by scripts/dev/build-usd.sh (oneTBB is the only external library) and nothing else.
#
#   cmake -S workers/usd-import -B target/usd-import -G Ninja -DCFA4_USD_PREFIX=$PWD/target/usd-install
#   cmake --build target/usd-import
cmake_minimum_required(VERSION 3.22)
project(cfa4_usd_import CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CFA4_USD_PREFIX "" CACHE PATH "install prefix of scripts/dev/build-usd.sh")
if(NOT CFA4_USD_PREFIX)
  message(FATAL_ERROR "set -DCFA4_USD_PREFIX=<the build-usd.sh install prefix>")
endif()
list(APPEND CMAKE_PREFIX_PATH "${CFA4_USD_PREFIX}")
find_package(pxr REQUIRED CONFIG PATHS "${CFA4_USD_PREFIX}" NO_DEFAULT_PATH)
add_executable(cfa4-usd-import main.cc)
target_include_directories(cfa4-usd-import PRIVATE "${CFA4_USD_PREFIX}/include")
target_link_libraries(cfa4-usd-import PRIVATE usd sdf tf vt gf usdGeom usdUtils)
set_target_properties(cfa4-usd-import PROPERTIES BUILD_RPATH "${CFA4_USD_PREFIX}/lib" INSTALL_RPATH "$ORIGIN/../lib")
