#!/usr/bin/env bash
# download.sh <networks dir>: downloads the networks of networks.txt. Needs curl and 7z.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$1"
cd "$1"
fetch() { curl -fsSL --retry 3 --create-dirs -o "$1" "$2"; }

archive() {
  [ -f "$1/nn.bin" ] && return
  fetch "$1/archive" "https://github.com/$2"
  7z e -y -bso0 -bsp0 -o"$1" "$1/archive" -r nn.bin
  rm "$1/archive"
}

for network in micro mini; do
  for file in nn.bin progress.bin; do
    [ -f "$network/$file" ] || fetch "$network/$file" "https://image.nari-note.com/engine/20261201-a572de4/tsuyouraou-$network/$file"
  done
done
archive suisho5 yaneurao/YaneuraOu/releases/download/suisho5/Suisho5.7z
archive tanuki-wcsc33 nodchip/tanuki-/releases/download/tanuki-wcsc33-2023-05-04/tanuki-wcsc33-2023-05-04.7z
archive tanuki-denryu2 nodchip/tanuki-/releases/download/tanuki-denryu2/tanuki-denryu2.7z
archive halfkpe9 tttak/YaneuraOu/releases/download/HalfKPE9_20240313b/HalfKPE9_20240313.zip
archive kp yaneurao/YaneuraOu/releases/download/20190212_k-p-256-32-32/20190212_k-p-256-32-32.zip
sha256sum --check --quiet "$here/networks.sha256"
