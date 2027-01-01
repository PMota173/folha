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
id=io.github.pmota173.folha
icon="$share/icons/hicolor/scalable/apps/$id.svg"
fallback="$share/icons/hicolor/192x192/apps/$id.png"
install -Dm755 target/release/folha "$HOME/.local/bin/folha"
if command -v omarchy-theme-set-icons >/dev/null; then
  for set in papercraft arcade; do
    install -Dm644 "data/omarchy/icons/$set/$id.svg.tpl" "$HOME/.config/omarchy/icons/$set/$id.svg.tpl"
  done
  # Fallback for Omarchy's `original` set: PNG in 192x192 loses to the themed SVG in scalable/apps
  # in Omarchy's launcher, GTK and Qt, and shows whenever Omarchy removes the themed symlink.
  if command -v rsvg-convert >/dev/null; then
    mkdir -p "${fallback%/*}"
    rsvg-convert -w 192 -h 192 "data/$id.svg" -o "$fallback"
  elif command -v magick >/dev/null; then
    mkdir -p "${fallback%/*}"
    magick -background none -density 384 "data/$id.svg" -resize 192x192 "$fallback"
  fi
  # Remove a copy from an earlier install.sh so Omarchy can link the themed icon.
  if [ -f "$icon" ] && [ ! -L "$icon" ] && command -v cmp >/dev/null && cmp -s "data/$id.svg" "$icon"; then
    rm -f "$icon"
  fi
  omarchy-theme-set-icons || true
else
  install -Dm644 "data/$id.svg" "$icon"
fi
install -Dm644 "data/$id.desktop" "$share/applications/$id.desktop"
# The launcher may not look in ~/.local/bin.
sed -i "s|^Exec=folha|Exec=\"$HOME/.local/bin/folha\"|" "$share/applications/$id.desktop"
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
