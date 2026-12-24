#!/bin/sh
# Builds folha and puts it in the app launcher, for this user only.
set -eu
cd "$(dirname "$0")"
missing=
command -v cargo >/dev/null || missing="$missing Rust,"
command -v pkg-config >/dev/null || missing="$missing pkg-config,"
if [ -z "$missing" ]; then
  pkg-config --atleast-version=4.18 gtk4 || missing="$missing GTK 4.18 or newer,"
  pkg-config --exists webkitgtk-6.0 || missing="$missing WebKitGTK 6,"
fi
if [ -n "$missing" ]; then
  echo "folha needs:${missing%,}. The README lists the packages of each system." >&2
  exit 1
fi
cargo build --release --locked
share="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 target/release/folha "$HOME/.local/bin/folha"
install -Dm644 data/io.github.pmota173.folha.svg "$share/icons/hicolor/scalable/apps/io.github.pmota173.folha.svg"
install -Dm644 data/io.github.pmota173.folha.desktop "$share/applications/io.github.pmota173.folha.desktop"
# The launcher may not look in ~/.local/bin.
sed -i "s|^Exec=folha|Exec=\"$HOME/.local/bin/folha\"|" "$share/applications/io.github.pmota173.folha.desktop"
# Its name before 0.2.
rm -f "$share/applications/dev.pmota.folha.desktop" "$share/icons/hicolor/scalable/apps/dev.pmota.folha.svg"
# So that .epub files open with it.
if command -v update-desktop-database >/dev/null; then update-desktop-database -q "$share/applications"; fi
for font in data/fonts/*.ttf; do
  install -Dm644 "$font" "$share/fonts/folha/${font##*/}"
done
install -Dm644 data/fonts/OFL.txt "$share/fonts/folha/OFL.txt"
fc-cache "$share/fonts/folha"
echo "done: open \"folha\" from the app launcher"
case ":$PATH:" in
  *":$HOME/.local/bin:"*) ;;
  *) echo "to use \"folha\" in the terminal, add ~/.local/bin to your PATH" ;;
esac
