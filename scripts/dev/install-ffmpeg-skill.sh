#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Installs the pinned ffmpeg-skill (docs/plans/CFA4-FFMPEG-SKILL-PLAN-001.md) for development, without sudo:
# $XDG_DATA_HOME/cfa4/ffmpeg-skill/VERSION (default ~/.local/share/...). Only scripts/, LICENSE, package.json
# and a CFA4-PIN file are kept (no MCP server, installer or demos). `cfa4-cli media-ops doctor` finds it.
#
#   scripts/dev/install-ffmpeg-skill.sh            exit 0: installed (or already there)
#   CFA4_FFMPEG_SKILL_SRC=/path/to/checkout ...    use a local checkout instead of cloning (it must be the pinned commit)
#
# The version and commit are the pin of crates/media-ops/src/runtime.rs; the quarterly review changes both
# there and here in one PR (the script checks they agree).
set -euo pipefail

version="2.22.1"
commit="8b6c30528d70b262d8211c6ad0cf88b0de93d8c2"
repo_url="https://github.com/kajisho5/ffmpeg-skill.git"

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
if ! grep -q "PINNED_VERSION: &str = \"$version\"" "$root/crates/media-ops/src/runtime.rs" ||
   ! grep -q "PINNED_COMMIT: &str = \"$commit\"" "$root/crates/media-ops/src/runtime.rs"; then
  echo "install-ffmpeg-skill.sh: its pin differs from crates/media-ops/src/runtime.rs" >&2
  exit 1
fi

data="${XDG_DATA_HOME:-$HOME/.local/share}"
dest="$data/cfa4/ffmpeg-skill/$version"
if [[ -f "$dest/CFA4-PIN" ]] && grep -qx "commit=$commit" "$dest/CFA4-PIN"; then
  echo "ffmpeg-skill $version is already installed: $dest"
  exit 0
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
if [[ -n "${CFA4_FFMPEG_SKILL_SRC:-}" ]]; then
  src="$CFA4_FFMPEG_SKILL_SRC"
else
  src="$work/src"
  git clone --quiet --no-checkout "$repo_url" "$src"
  git -C "$src" checkout --quiet --detach "$commit"
fi
if [[ "$(git -C "$src" rev-parse HEAD)" != "$commit" ]]; then
  echo "install-ffmpeg-skill.sh: $src is not at the pinned commit $commit" >&2
  exit 1
fi

stage="$work/stage"
mkdir -p "$stage"
cp -r "$src/scripts" "$src/LICENSE" "$src/package.json" "$stage/"
find "$stage" -name '__pycache__' -type d -prune -exec rm -rf {} +
printf 'version=%s\ncommit=%s\nsource=%s\n' "$version" "$commit" "$repo_url" > "$stage/CFA4-PIN"

mkdir -p "$(dirname "$dest")"
rm -rf "$dest.new"
cp -r "$stage" "$dest.new"
rm -rf "$dest"
mv "$dest.new" "$dest"
echo "installed ffmpeg-skill $version at $dest"
