#!/usr/bin/env bash
# Builds the DCP-o-matic CFA4 pins (plan CFA4-DCPOMATIC-001 D8/D10): the command-line tools of
# DCP-o-matic 2.18.51, no GUI, their libraries, and the patched OpenSSL `dcpomatic2_openssl` next
# to the tools. Same chain as the DCPOM-01 audit (docs/audit/DCPOM-01-DCPOMATIC-SURVEY-2026-11-13.md).
#
#   DCPOM_DIR=~/dcpom scripts/dev/build-dcpomatic.sh
#   export CFA4_DCPOMATIC_BIN_DIR=$DCPOM_DIR/prefix/bin
#   export LD_LIBRARY_PATH=$DCPOM_DIR/prefix/lib64:$DCPOM_DIR/prefix/lib
#
# Every source is checked out at a fixed commit and the commit is verified. Steps already done are
# skipped (marker files), so a cached $DCPOM_DIR rebuilds nothing. Installs build packages with
# apt unless DCPOM_SKIP_APT=1.
#
# For the CFA4 .deb (phase DCPOM-5, packaging/linux/stage-dcpomatic.sh) build into its own
# $DCPOM_DIR with DCPOM_RUNTIME_DIR=/usr/lib/cfa4/dcpomatic: DCP-o-matic compiles in the folder
# where it finds libdcp's data (share/libdcp: language tags, schemas), so that build runs only
# once installed there. Without it (development, CI tests) that folder is $DCPOM_DIR/prefix.
# The package build links DCP-o-matic against CFA4's own FFmpeg (DCPOM_FFMPEG_PREFIX, default
# /opt/cfa4/ffmpeg-VERSION of packaging/ffmpeg-version.env; scripts/dev/fetch-ffmpeg.sh or
# build-ffmpeg.sh), which the .deb carries anyway: Ubuntu's libavcodec pulls in x264 and x265, which
# belong only in cfa4-restricted-extras (docs/licensing.md section 7).
set -euo pipefail
# The pinned DCP-o-matic release (the tag of the commit fetched below). stage-dcpomatic.sh,
# packaging/linux/package.sh, scripts/release/build-cfa4-four-formats.sh and
# scripts/release/verify_cfa4_packages.py read it from this line (CFA4-DCPOMATIC-002 K5).
DCPOMATIC_VERSION=2.18.51
D=${DCPOM_DIR:-$HOME/dcpom}
P=$D/prefix
mkdir -p "$D" "$P/include" "$P/bin"
export PKG_CONFIG_PATH=$P/lib64/pkgconfig:$P/lib/pkgconfig:$P/lib/x86_64-linux-gnu/pkgconfig
export LD_LIBRARY_PATH=$P/lib64:$P/lib:$P/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}
export PATH=$P/bin:$PATH
# fast_float first: Ubuntu 24.04's is too old for libdcp
export CXXFLAGS="-O2 -I$P/include"
J=$(nproc)
t() { echo "=== $(date +%T) $*"; }

# The system packages are checked on every run, not by a marker file: a CI cache restores $D
# onto a fresh runner that has none of them.
if [[ "${DCPOM_SKIP_APT:-0}" != 1 ]]; then
  pkgs=(build-essential pkg-config python3 git cmake perl
    libboost-all-dev libxml++2.6-dev libxmlsec1-dev libssl-dev libopenjp2-7-dev
    libavformat-dev libavcodec-dev libavfilter-dev libswscale-dev libswresample-dev libavutil-dev libavdevice-dev
    libsamplerate0-dev libglib2.0-dev libzip-dev libfontconfig1-dev libpangomm-1.4-dev libcairomm-1.0-dev
    libcurl4-openssl-dev libssh-dev libicu-dev libsndfile1-dev libsigc++-2.0-dev libxerces-c-dev
    libfmt-dev libnanomsg-dev libsqlite3-dev libpng-dev libjpeg-dev libfreetype-dev libharfbuzz-dev
    libpolkit-gobject-1-dev libasound2-dev gettext)
  # FFmpeg 8 (Ubuntu 26.04) has no libpostproc; DCP-o-matic 2.18.51 builds without it
  # (its wscript then sets DCPOMATIC_FFMPEG_8), FFmpeg 7 (Ubuntu 24.04) still wants it.
  if [[ -n ${DCPOM_RUNTIME_DIR:-} ]]; then
    # The package build links CFA4's FFmpeg (below), never Ubuntu's FFmpeg development packages.
    mapfile -t pkgs < <(printf '%s\n' "${pkgs[@]}" | grep -vE '^lib(av[a-z]+|sw[a-z]+|postproc)-dev$')
  elif apt-cache show libpostproc-dev >/dev/null 2>&1; then
    pkgs+=(libpostproc-dev)
  fi
  if ! dpkg -s "${pkgs[@]}" >/dev/null 2>&1; then
    t apt
    S=; [[ $(id -u) == 0 ]] || S=sudo
    $S apt-get update -qq
    $S apt-get install -y -qq --no-install-recommends "${pkgs[@]}" >/dev/null
  fi
fi

# The package build (DCPOM_RUNTIME_DIR): DCP-o-matic's own --destdir at configure time sets the
# folder it looks for libdcp's data in (its wscript: INSTALL_PREFIX); `waf install` still installs
# into $P. libdcp and DCP-o-matic link CFA4's FFmpeg (see the top of this file). The mode is recorded in
# $D/.mode, and a build made in another mode is redone from the start.
runtime=${DCPOM_RUNTIME_DIR:-$P}
mode=$runtime
if [[ $runtime != "$P" ]]; then
  # shellcheck source=../../packaging/ffmpeg-version.env
  . "$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)/packaging/ffmpeg-version.env"
  ffmpeg=${DCPOM_FFMPEG_PREFIX:-/opt/cfa4/ffmpeg-$CFA4_FFMPEG_VERSION}
  [[ -s $ffmpeg/lib/pkgconfig/libavcodec.pc ]] || { echo "no CFA4 FFmpeg in $ffmpeg (scripts/dev/fetch-ffmpeg.sh)" >&2; exit 1; }
  # CFA4's FFmpeg 9 has no libpostproc; Ubuntu's (an older FFmpeg) would be linked beside it.
  if pkg-config --exists libpostproc; then
    echo "libpostproc-dev is installed: the package build would mix Ubuntu's FFmpeg into CFA4's (apt remove libpostproc-dev)" >&2
    exit 1
  fi
  export PKG_CONFIG_PATH=$ffmpeg/lib/pkgconfig:$PKG_CONFIG_PATH
  export LD_LIBRARY_PATH=$ffmpeg/lib:$LD_LIBRARY_PATH
  mode="$runtime ffmpeg=$ffmpeg"
fi
if [[ $(cat "$D/.mode" 2>/dev/null) != "$mode" ]]; then
  for m in "$D"/.done-*; do
    [[ -e $m ]] || continue
    name=${m##*/.done-}
    rm -f "$m"
    [[ -d $D/$name ]] && (cd "$D/$name" && python3 waf distclean >/dev/null 2>&1 || true)
  done
  rm -rf "$P/lib" "$P/lib64" "$P/share" "$P/bin"
  mkdir -p "$P/bin"
  echo "$mode" >"$D/.mode"
fi

# name, url, commit. Full clones: the version strings come from `git describe` (a shallow
# clone printed "2.18.51 fatal: amb" in the audit). git.carlh.net is at times unreachable or drops
# the connection, so a clone gets $DCPOM_FETCH_TRIES tries (default 5) with growing waits between
# them; one that stalls (under 1 kB/s for a minute) or runs for 20 minutes counts as failed. It
# is made beside its final place, so an interrupted one is never taken for a complete one.
fetch() {
  local name=$1 url=$2 commit=$3 tries=${DCPOM_FETCH_TRIES:-5} try=1
  if [[ ! -d $D/$name/.git ]]; then
    t "fetch $name"
    while :; do
      rm -rf "${D:?}/$name.part"
      timeout 1200 git -c http.lowSpeedLimit=1000 -c http.lowSpeedTime=60 clone -q "$url" "$D/$name.part" && break
      (( try < tries )) || { echo "$name: $url could not be cloned in $tries tries" >&2; exit 1; }
      t "fetch $name: try $try of $tries failed; waiting $((try * ${DCPOM_FETCH_WAIT:-30})) s"
      sleep $((try * ${DCPOM_FETCH_WAIT:-30}))
      try=$((try + 1))
    done
    rm -rf "${D:?}/$name"
    mv "$D/$name.part" "$D/$name"
  fi
  git -C "$D/$name" -c advice.detachedHead=false checkout -q "$commit"
  [[ $(git -C "$D/$name" rev-parse HEAD) == "$commit" ]] || { echo "$name is not at $commit" >&2; exit 1; }
}
fetch asdcplib https://git.carlh.net/git/asdcplib.git 98aa300e42aff7078cc767af14712200362a1843  # v1.0.10
fetch libcxml https://git.carlh.net/git/libcxml.git efde22cde088969f7f7edb23593bbb22a65f5eea    # v0.17.17
fetch libdcp https://git.carlh.net/git/libdcp.git 891facc8ce17cd767948ac5c2eb629bca5288f64      # v1.10.64
fetch libsub https://git.carlh.net/git/libsub.git 60c9a08ff01c354468e575c7229638368f286726      # v1.6.65
fetch leqm-nrt https://git.carlh.net/git/leqm-nrt.git 3913040723f746c0b4a59cb55cd8a23030ea49a2
fetch libttf https://git.carlh.net/git/libttf.git 6d830c63ba53993f2818b4fb61dbc17284f8f557      # v0.0.7
fetch openssl https://git.carlh.net/git/openssl.git 54298369cacfe0ae01c5aa42ace8a463fd2e7a2e    # 3.2.0 + notBefore patch
fetch dcpomatic https://github.com/cth103/dcpomatic.git 920fb9b04461eb28558407dd76611a751942e4ba  # v2.18.51
[[ $(git -C "$D/dcpomatic" describe --tags) == "v$DCPOMATIC_VERSION" ]] || { echo "dcpomatic: tag v$DCPOMATIC_VERSION missing" >&2; exit 1; }
if [[ ! -d $P/include/fast_float ]]; then
  t fast_float
  fetch fast_float https://github.com/fastfloat/fast_float.git 50a80a73ab2ab256ba1c3bf86923ddd8b4202bc7  # v8.0.2
  # Copied beside its final place first: a CI cache also keeps an unfinished build.
  rm -rf "$P/include/fast_float.part"
  cp -r "$D/fast_float/include/fast_float" "$P/include/fast_float.part"
  mv "$P/include/fast_float.part" "$P/include/fast_float"
fi

waf_build() { # dir, extra configure args
  [[ -e $D/.done-$1 ]] && return 0
  t "build $1"
  (cd "$D/$1" && python3 waf configure --prefix="$P" $2 && python3 waf build -j"$J" && python3 waf install)
  touch "$D/.done-$1"
}
waf_build asdcplib ""
waf_build libcxml "--disable-tests"
waf_build libdcp "--disable-tests --disable-examples --disable-dumpimage"
waf_build libsub "--disable-tests"
waf_build leqm-nrt ""
waf_build libttf ""
dcpomatic_args="--disable-gui --disable-tests"
[[ $runtime == "$P" ]] || dcpomatic_args+=" --destdir=$runtime"
waf_build dcpomatic "$dcpomatic_args"

if [[ ! -x $P/bin/dcpomatic2_openssl ]]; then
  t "build dcpomatic2_openssl"
  (cd "$D/openssl" && ./Configure no-shared no-tests -fPIC >/dev/null && make -s -j"$J" build_programs >/dev/null)
  # A half-copied tool would pass the -x test above in the next run, so it gets its name last.
  cp "$D/openssl/apps/openssl" "$P/bin/dcpomatic2_openssl.part"
  mv "$P/bin/dcpomatic2_openssl.part" "$P/bin/dcpomatic2_openssl"
fi

t "check"
# A build for another folder looks for libdcp's data there, which does not exist yet; DCP-o-matic's
# APPDIR (AppImage) setting points it at $APPDIR/usr/share/libdcp instead, for this check only.
# CFA4 never passes APPDIR to the tools (cfa4-dcpomatic clears their environment).
check_env=()
if [[ $runtime != "$P" ]]; then
  appdir=$D/.check-appdir
  mkdir -p "$appdir/usr/share"
  ln -sfn "$P/share/libdcp" "$appdir/usr/share/libdcp"
  check_env=(APPDIR="$appdir")
fi
v=$(env "${check_env[@]}" "$P/bin/dcpomatic2_cli" --version | head -n1)
echo "$v"
[[ $v == "dcpomatic version $DCPOMATIC_VERSION"* && $v != *fatal* ]] || { echo "unexpected version: $v" >&2; exit 1; }
du -sh "$P"
