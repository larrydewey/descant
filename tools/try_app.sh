#!/bin/bash
# Uses the finished app the way a person would, on a screen and sound card that exist only for the test:
# starts a song, writes notes, plays them, and checks that sound came out and the song was saved.
#
#     tools/try_app.sh path/to/Descant [folder for pictures]
#
# Needs xvfb, openbox, xdotool, imagemagick, pulseaudio and python3 or od.
set -eu
app=$1
shots=${2:-$(mktemp -d)}
work=$(mktemp -d)
export DISPLAY=:77 HOME=$work DESCANT_SONGS=$work/songs XDG_RUNTIME_DIR=$work/run
mkdir -p -m 700 "$XDG_RUNTIME_DIR" "$shots"
trap 'kill $(jobs -p) 2>/dev/null; pulseaudio --kill 2>/dev/null || true' EXIT
Xvfb :77 -screen 0 1440x900x24 >/dev/null 2>&1 &
sleep 1
openbox >/dev/null 2>&1 &
pulseaudio --start --exit-idle-time=-1 --load="module-null-sink sink_name=test" --load=module-native-protocol-unix 2>/dev/null
pactl set-default-sink test
printf 'pcm.!default { type pulse }\nctl.!default { type pulse }\n' > "$HOME/.asoundrc"

"$app" > "$shots/log.txt" 2>&1 &
for _ in $(seq 60); do
    window=$(xdotool search --name Descant 2>/dev/null | tail -1) && [ -n "$window" ] && break
    sleep 0.5
done
[ -n "${window:-}" ] || { echo "The window never opened"; cat "$shots/log.txt"; exit 1; }
sleep 4
picture() { import -window root "$shots/$1.png"; }
click() { xdotool mousemove --sync "$1" "$2" click 1; sleep "${3:-1}"; }
xdotool windowactivate --sync "$window" windowsize --sync "$window" 1440 870 windowmove "$window" 0 0 || true
sleep 2
picture 1-home
# The first tile: a tune.
click 300 275 3
xdotool type --delay 160 "c8defg4ge2"
sleep 1
picture 2-written
parec -d test.monitor --format=s16le --rate=48000 --channels=2 > "$work/sound.raw" &
listener=$!
sleep 1
xdotool key Home
sleep 0.5
xdotool key space
sleep 3
picture 3-playing
xdotool key space
sleep 1
kill $listener
xdotool key ctrl+2
sleep 2
picture 4-page
sleep 1
ls "$DESCANT_SONGS"/*.descant || { echo "The song was not saved"; exit 1; }
# The loudest moment, out of 32768.
peak=$(od -An -v -t d2 -w2 "$work/sound.raw" | tr -d '-' | sort -n | tail -1 | tr -d ' ')
echo "Loudest moment: $peak"
[ "$peak" -gt 1500 ] || { echo "No sound came out"; cat "$shots/log.txt"; exit 1; }
if [ -s "$shots/log.txt" ]; then cat "$shots/log.txt"; fi
echo "The app works."
