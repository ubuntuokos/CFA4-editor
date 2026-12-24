#!/usr/bin/env bash
# Write the Ubuntu source package inputs (CFA4-TERJESZTES-001 T1): vendor the crates (needs the
# network), pack the orig tarball and unpack a tree ready for dpkg-buildpackage -S / sbuild.
#   scripts/release/make-source-package.sh <output-dir>
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT="$(mkdir -p "${1:?usage: make-source-package.sh <output-dir>}" && cd "$1" && pwd)"
VERSION="$(dpkg-parsechangelog -l "$ROOT/debian/changelog" -S Version)"
UPSTREAM="${VERSION%%-*}"
TREE="$OUT/cfa4-$UPSTREAM"
[ ! -e "$TREE" ] || { echo "error: $TREE already exists" >&2; exit 1; }
mkdir -p "$TREE"
git -C "$ROOT" archive HEAD | tar -x -C "$TREE"
rm -rf "$TREE/debian"
(cd "$TREE" && cargo vendor --locked rust-vendor >/dev/null)
tar -C "$OUT" --sort=name --owner=0 --group=0 --numeric-owner -cJf "$OUT/cfa4_$UPSTREAM.orig.tar.xz" "cfa4-$UPSTREAM"
git -C "$ROOT" archive HEAD debian | tar -x -C "$TREE"
# the vendored crates, recorded in the source package (plan CFA4-TERJESZTES-001 A2)
python3 -I - "$TREE" <<'PY'
import pathlib, sys, tomllib

tree = pathlib.Path(sys.argv[1])
crates = []
for manifest in sorted((tree / "rust-vendor").glob("*/Cargo.toml")):
    package = tomllib.loads(manifest.read_text(encoding="utf-8"))["package"]
    crates.append(f"{package['name']}@{package['version']}")
control = tree / "debian" / "control"
field = "XS-Vendored-Sources-Rust: " + ", ".join(crates) + "\n"
control.write_text(control.read_text(encoding="utf-8").replace("Build-Depends:\n", field + "Build-Depends:\n", 1), encoding="utf-8")
PY
echo "source tree: $TREE"
