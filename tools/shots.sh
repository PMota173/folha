#!/bin/bash
# Drives folha in a hidden screen and takes pictures, to see a change without touching the real app.
#
#   tools/shots.sh NAME WIDTHxHEIGHT THEME step...
#
# THEME is one of Omarchy's, or - for the current one. Steps, in order:
#   k:KEY press    t:TEXT type (capitals too: t:J)    c:X,Y click    d:X,Y,X2,Y2 drag    s:SECONDS wait    p:LABEL picture    x:COMMAND run in the test home
#
#   tools/shots.sh note 1600x900 - k:Return s:2 k:f s:.5 p:notes
#
# Pictures go to target/shots/NAME-LABEL.png. Each run has its own HOME, D-Bus and Wayland, with a copy
# of ~/Books and of the reading state, or of the home in FOLHA_PROFILE. Several can run at once.
# Needs sway, grim and wtype. BIN chooses another binary.
set -u
[ $# -ge 3 ] || { sed -n '2,15p' "$0"; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)
export NAME=$1 SHOTS=$root/target/shots BIN=${BIN:-$root/target/debug/folha}
export ROOT=$root SIZE=$2; theme=$3; shift 3
# Sockets need a short path.
RUN=$(mktemp -d /tmp/folha-XXXXXX); export RUN
trap 'rm -rf "$RUN"' EXIT
mkdir -p "$SHOTS" "$RUN/home/.local/state" "$RUN/home/.local/share"
if [ -n "${FOLHA_PROFILE:-}" ]; then
  cp -r "$FOLHA_PROFILE/." "$RUN/home/"
else
  cp -r "$HOME/Books" "$RUN/home/Books"
  cp -r "$HOME/.local/state/folha" "$RUN/home/.local/state/folha" 2>/dev/null
fi
# The state has full paths, which would lead back to the real books.
state=$RUN/home/.local/state/folha/state.json
[ -f "$state" ] && sed -i "s#$HOME/Books#$RUN/home/Books#g" "$state"
current=$RUN/home/.local/state/omarchy/current
rm -rf "$current"; mkdir -p "$current"
if [ "$theme" = - ]; then from=$HOME/.local/state/omarchy/current/theme; else from=$HOME/.local/share/omarchy/themes/$theme; fi
cp -rL "$from" "$current/theme"
cp -r "$root/data/fonts" "$RUN/home/.local/share/fonts"
# Rules here can replace the app's font. A made-up reader has none, and shows what everyone gets.
[ -n "${FOLHA_PROFILE:-}" ] || { mkdir -p "$RUN/home/.config"; cp -rL "$HOME/.config/fontconfig" "$RUN/home/.config/" 2>/dev/null; }
cat > "$RUN/sway.conf" <<END
output HEADLESS-1 resolution $SIZE position 0 0
default_border none
default_floating_border none
END
cat > "$RUN/go.sh" <<'END'
sway -c "$RUN/sway.conf" > "$RUN/sway.log" 2>&1 & SWAY=$!
for _ in $(seq 50); do W=$(ls "$XDG_RUNTIME_DIR" | grep -m1 '^wayland-[0-9]*$') && break; sleep .1; done
export WAYLAND_DISPLAY=$W
"$BIN" > "$RUN/app.log" 2>&1 & APP=$!
# One keyboard for the whole run: without any the window loses the focus between keys.
wtype -s 90000 -k Shift_L & KEYS=$!
sleep 2
for step in "$@"; do
  v=${step#*:}
  case $step in
    k:*) wtype -s 60 -k "$v" -s 40; sleep .1;;
    t:*) wtype -s 60 "$v" -s 40; sleep .3;;
    c:*) python3 "$ROOT/tools/click.py" ${v/,/ } ${SIZE/x/ }; sleep .2;;
    d:*) v=${v//,/ }; set -- $v; python3 "$ROOT/tools/click.py" $1 $2 ${SIZE/x/ } $3 $4; sleep .3;;
    s:*) sleep "$v";;
    p:*) grim "$SHOTS/$NAME-$v.png" && echo "$SHOTS/$NAME-$v.png" >&3;;
    x:*) bash -c "$v";;
    *) echo "unknown step: $step" >&3;;
  esac
done
kill $KEYS $APP $SWAY 2>/dev/null; wait 2>/dev/null
END
env -u HYPRLAND_INSTANCE_SIGNATURE -u SWAYSOCK -u WAYLAND_DISPLAY -u DISPLAY \
  -u XDG_STATE_HOME -u XDG_CONFIG_HOME -u XDG_DATA_HOME -u XDG_CACHE_HOME \
  HOME="$RUN/home" XDG_RUNTIME_DIR="$RUN" WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
  GSK_RENDERER=cairo LIBGL_ALWAYS_SOFTWARE=1 timeout 80 dbus-run-session -- bash "$RUN/go.sh" "$@" 3>&1 >/dev/null 2>&1
# Only what the app itself had to say.
grep -viE 'dconf|portal|a11y|at-spi|credentials|xdph|wayland compositor|^$' "$RUN/app.log" | head -20
