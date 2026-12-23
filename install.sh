#!/bin/sh
# Builds folha and puts it in the app launcher, for this user only.
set -eu
cd "$(dirname "$0")"
cargo build --release --locked
share="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 target/release/folha "$HOME/.local/bin/folha"
install -Dm644 data/dev.pmota.folha.svg "$share/icons/hicolor/scalable/apps/dev.pmota.folha.svg"
install -Dm644 data/dev.pmota.folha.desktop "$share/applications/dev.pmota.folha.desktop"
for font in data/fonts/*.ttf; do
  install -Dm644 "$font" "$share/fonts/folha/${font##*/}"
done
install -Dm644 data/fonts/OFL.txt "$share/fonts/folha/OFL.txt"
fc-cache "$share/fonts/folha"
echo "pronto: abra \"folha\" pelo menu de aplicativos"
