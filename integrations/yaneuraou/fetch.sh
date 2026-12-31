#!/usr/bin/env bash
# fetch.sh <directory>: checks out the supported YaneuraOu there and applies the patch.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
git init --quiet "$1"
git -C "$1" fetch --quiet --depth 1 https://github.com/yaneurao/YaneuraOu.git "$(cat "$here/YANEURAOU_REF")"
git -C "$1" checkout --quiet FETCH_HEAD
git -C "$1" apply "$here/yaneuraou.patch"
