#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Package test of CFA4's DCP-o-matic (plan CFA4-DCPOMATIC-001 phase DCPOM-5, D9): stage the build
# as the .deb carries it (stage-dcpomatic.sh), install that tree into /usr/lib/cfa4/dcpomatic the
# way dpkg would, then check that
#   - every library the tools load resolves, from the private folder or an Ubuntu package that
#     the .deb Depends on, never from the build folder;
#   - DCP-o-matic is not reachable outside CFA4: nothing on PATH, no .desktop file, no man page;
#   - CFA4 finds it with no setting at all (`dcpomatic.status` of the cfa4-cli engine);
#   - CFA4 makes real DCPs with it (SMPTE and Interop, validated full-integrity; encrypted + KDM,
#     played after dcp.loadKdm): the tests of the CI job dcpomatic.yml, run against the installed
#     folder instead of the build.
#
#   sudo is used to write /usr/lib/cfa4/dcpomatic (a CI runner or a disposable container only).
#   DCPOM_DIR=... test-dcpomatic-install.sh [--keep-installed]
#
# DCPOM_DIR is a build made with DCPOM_RUNTIME_DIR=/usr/lib/cfa4/dcpomatic
# (scripts/dev/build-dcpomatic.sh). Refuses to run when /usr/lib/cfa4/dcpomatic already exists
# (an installed CFA4 package): the test never overwrites it.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
DEST=/usr/lib/cfa4/dcpomatic
keep=0
[[ "${1:-}" == --keep-installed ]] && keep=1
: "${DCPOM_DIR:?DCPOM_DIR must name a DCP-o-matic build for $DEST}"
# the real path: ldd prints resolved paths (CI spells it $GITHUB_WORKSPACE/../dcpom/package)
DCPOM_DIR="$(cd "$DCPOM_DIR" && pwd -P)"
fail() { echo "FAIL: $*" >&2; exit 1; }
S=; [[ $(id -u) == 0 ]] || S=sudo
[[ -e $DEST ]] && fail "$DEST already exists (an installed CFA4?); this test does not overwrite it"

work="$(mktemp -d)"
cleanup() {
  rm -rf "$work"
  if (( ! keep )); then $S rm -rf "$DEST"; $S rmdir /usr/lib/cfa4 2>/dev/null || true; fi
}
trap cleanup EXIT

echo "==> stage (as the .deb carries it)"
bash "$ROOT/packaging/linux/stage-dcpomatic.sh" --build "$DCPOM_DIR" --dest "$work/root$DEST" \
  --depends-out "$work/depends.txt" --source-out "$work/source.tar.gz"
echo "Depends: $(paste -sd, "$work/depends.txt")"
listing="$(tar -tzf "$work/source.tar.gz")"
for want in /dcpomatic/src/tools/dcpomatic_cli.cc /libdcp/src/cpl.cc /openssl/LICENSE.txt /build-dcpomatic.sh /stage-dcpomatic.sh /BUILDINFO; do
  grep -q -- "$want\$" <<<"$listing" || fail "the source archive lacks $want"
done

echo "==> install into $DEST"
$S mkdir -p "$(dirname "$DEST")"
$S cp -a "$work/root$DEST" "$DEST"

echo "==> libraries resolve from $DEST, CFA4's FFmpeg or Ubuntu packages, never from the build"
# shellcheck source=packaging/ffmpeg-version.env
. "$ROOT/packaging/ffmpeg-version.env"
[[ -d /opt/cfa4/ffmpeg-$CFA4_FFMPEG_VERSION/lib ]] || fail "CFA4's FFmpeg (the .deb carries it) is not in /opt/cfa4/ffmpeg-$CFA4_FFMPEG_VERSION (scripts/dev/fetch-ffmpeg.sh)"
# shellcheck disable=SC2046
dpkg -s $(cat "$work/depends.txt") >/dev/null || fail "a package of the Depends is not installed"
for t in "$DEST"/bin/*; do
  out="$(env -u LD_LIBRARY_PATH ldd "$t")"
  if grep -q 'not found' <<<"$out"; then fail "$t: $(grep 'not found' <<<"$out")"; fi
  if grep -qF -- "$DCPOM_DIR" <<<"$out"; then fail "$t loads a library from the build folder $DCPOM_DIR"; fi
  if grep -qE 'libx26[45]\.so' <<<"$out"; then fail "$t loads a patent-restricted library: $(grep -E 'libx26[45]' <<<"$out")"; fi
  while read -r name _ path _; do
    case "$name" in libdcp-1.0.so | libav*.so.* | libsw*.so.*) ;; *) continue ;; esac
    case "$(readlink -f -- "$path")" in
      "$DEST"/lib/* | /opt/cfa4/ffmpeg-"$CFA4_FFMPEG_VERSION"/lib/*) ;;
      *) fail "$t loads $name from $path, not from $DEST or CFA4's FFmpeg" ;;
    esac
  done <<<"$out"
done
env -u LD_LIBRARY_PATH "$DEST/dcpomatic2_cli" --version | head -n1

echo "==> not reachable outside CFA4"
for t in dcpomatic2 dcpomatic2_cli dcpomatic2_create dcpomatic2_kdm_cli dcpomatic2_openssl; do
  if PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin command -v "$t" >/dev/null; then
    fail "$t is on PATH"
  fi
done
if find /usr/share/applications /usr/share/man -iname '*dcpomatic*' 2>/dev/null | grep -q .; then
  fail "a DCP-o-matic menu entry or man page is installed: $(find /usr/share/applications /usr/share/man -iname '*dcpomatic*')"
fi
find "$DEST" \( -name '*.desktop' -o -path '*/man/*' -o -path '*/icons/*' \) | grep -q . && fail "$DEST carries a .desktop file, man page or icon"
[[ -e $DEST/bin/dcpomatic2 ]] && fail "the DCP-o-matic GUI is installed"

echo "==> CFA4 finds it with no setting"
cargo build --locked --release -p cfa4-cli
status="$(echo '{"id":1,"method":"engine.execute","params":{"command":"dcpomatic.status","params":{}}}' \
  | env -u CFA4_DCPOMATIC_BIN_DIR -u LD_LIBRARY_PATH "${CARGO_TARGET_DIR:-$ROOT/target}/release/cfa4-cli" serve | head -n1)"
echo "$status"
python3 -c 'import json,sys; r=json.loads(sys.argv[1]); s=r.get("result",r); s=s.get("result",s) if isinstance(s,dict) else s
assert s.get("available") is True and s.get("version") == "2.18.51", s' "$status" || fail "dcpomatic.status does not report the installed 2.18.51"

echo "==> CFA4 makes real DCPs with the installed tools"
export CFA4_DCPOMATIC_BIN_DIR="$DEST"
unset LD_LIBRARY_PATH
cargo test --locked --release -p cfa4-dcpomatic --test real_dcpomatic -- --nocapture
cargo test --locked --release -p cfa4-engine --lib dcpomatic::real_tests -- --nocapture
echo "PASS: CFA4's DCP-o-matic installed in $DEST works and stays inside CFA4"
