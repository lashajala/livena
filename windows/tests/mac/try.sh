#!/bin/bash
# Uses Livena the way a person does, on a Mac with nobody at it (GitHub Actions), and takes pictures.
# A virtual cable carries what the Mac "plays" to its "microphone", so one speech file serves for everything.
# Never run this on your own Mac: it moves the mouse, types, and changes who may do what.
set -uo pipefail
[ -n "${GITHUB_ACTIONS:-}" ] || { echo "only for GitHub Actions"; exit 1; }
cd "$(dirname "$0")/../.."
out=$PWD/target/tried; mkdir -p "$out"; exec > >(tee "$out/log.txt") 2>&1
failed=()
check() { if [ "$2" = yes ]; then echo "ok    $1  ${3:-}"; else echo "FAIL  $1  ${3:-}"; failed+=("$1"); fi; }
is() { if "$@"; then echo yes; else echo no; fi; }
picture() { screencapture -x "$out/$1.png"; }
sw_vers

echo "--- prepare"
swiftc -O -o target/desk tests/mac/desk.swift || exit 1
desk=$PWD/target/desk
echo "protection: $(csrutil status)"
# The person at the desk has allowed everything.
allow() { # database, service, program, kind (0: a bundle, 1: a path)
  sudo sqlite3 "$1" "INSERT OR REPLACE INTO access (service, client, client_type, auth_value, auth_reason, auth_version, indirect_object_identifier, flags, last_modified) VALUES ('$2', '$3', $4, 2, 4, 1, 'UNUSED', 0, strftime('%s','now'));" || echo "could not allow $2 for $3"
}
system="/Library/Application Support/com.apple.TCC/TCC.db"; own="$HOME/Library/Application Support/com.apple.TCC/TCC.db"
everyone=("$desk"); p=$$
while [ "$p" -gt 1 ]; do everyone+=("$(ps -o comm= -p "$p")"); p=$(ps -o ppid= -p "$p" | tr -d ' '); done
printf 'started by: %s\n' "${everyone[@]}"
for who in "${everyone[@]}"; do for what in Accessibility PostEvent ListenEvent ScreenCapture; do allow "$system" "kTCCService$what" "$who" 1; done; done
for what in Accessibility PostEvent ListenEvent; do allow "$system" "kTCCService$what" ge.livena.desktop 0; done
for what in Microphone AudioCapture; do allow "$own" "kTCCService$what" ge.livena.desktop 0; done
sudo killall tccd; sleep 1
"$desk" cable
python3 - <<'P'
import wave
with wave.open("target/speech.wav", "wb") as w:
    w.setnchannels(1); w.setsampwidth(2); w.setframerate(16000)
    w.writeframes(open("../app/src/test/resources/jfk.pcm", "rb").read())
P
play() { afplay target/speech.wav & }

echo "--- install and start"
hdiutil attach -quiet -nobrowse -mountpoint target/disk target/Livena.dmg && cp -R target/disk/Livena.app /Applications/ && hdiutil detach -quiet target/disk
check "installed" "$(is test -x /Applications/Livena.app/Contents/MacOS/Livena)"
open --stderr "$out/livena.txt" /Applications/Livena.app
window() { # the window with this width
  "$desk" windows "$pid" | awk -v w="$1" '$3 >= w - 12 && $3 <= w + 12 { print; exit }'
}
pid=""; m=()
for i in $(seq 30); do sleep 1; pid=$(pgrep -x Livena) && read -ra m <<< "$(window 720)" && [ ${#m[@]} = 4 ] && break; done
sleep 3; picture 1-start
check "main window" "$(is test ${#m[@]} = 4)" "${m[*]}"
[ ${#m[@]} = 4 ] || { cat "$out/livena.txt"; exit 1; }
echo "memory: $(ps -o rss= -p "$pid" | awk '{print int($1/1024)}') MB"
at() { "$desk" click $((m[0] + $1)) $((m[1] + $2)); }
has() { if grep -qi "$1" <<< "$2"; then echo yes; else echo no; fi; }

echo "--- Listen"
at 460 300; sleep 3; picture 2-listen-ready
read -ra c <<< "$(window 456)"
check "card" "$(is test ${#c[@]} = 4)" "${c[*]}"
if [ ${#c[@]} = 4 ]; then
  open -a TextEdit; sleep 3; front=$("$desk" front)
  play; sleep 7; picture 3-listen-live; sleep 8; picture 4-listen-final
  read -ra c <<< "$(window 456)"
  check "card grew with its text" "$(is test "${c[3]}" -gt 100)" "${c[*]}"
  echo nothing | pbcopy
  "$desk" click $((c[0] + c[2] - 161)) $((c[1] + 41)) # Copy
  text=$(pbpaste); check "listened text" "$(has country "$text")" "$text"
  now=$("$desk" front); check "a click on the card leaves the other program in front" "$(is test "$now" = "$front")" "$front -> $now"
  "$desk" drag $((c[0] + 100)) $((c[1] + 12)) -200 -150
  read -ra d <<< "$(window 456)"
  check "dragged" "$(is test $((c[0] - d[0])) -gt 100)" "${c[*]} -> ${d[*]}"
  "$desk" drag $((d[0] + 4)) $((d[1] + 4)) -150 -120
  read -ra e <<< "$(window $((d[2] + 150)))"
  check "bigger by its corner" "$(is test "${e[3]:-0}" -gt $((d[3] + 100)))" "${d[*]} -> ${e[*]}"
  picture 4b-bigger
  read -ra e <<< "$("$desk" windows "$pid" | awk '$3 > 440 && $3 < 700 { print; exit }')"
  "$desk" click $((e[0] + e[2] - 29)) $((e[1] + 41)) # Stop
  check "card gone" "$(is test -z "$("$desk" windows "$pid" | awk '$3 > 440 && $3 < 700')")"
fi

echo "--- Voice typing"
osascript -e 'tell application "TextEdit" to quit saving no' > /dev/null 2>&1; sleep 1
: > target/notes.txt; open -a TextEdit target/notes.txt; sleep 4
check "TextEdit in front" "$(is test "$("$desk" front)" = com.apple.TextEdit)" "$("$desk" front)"
"$desk" down 59; sleep 1
read -ra b <<< "$(window 560)"
check "bar" "$(is test ${#b[@]} = 4)" "${b[*]}"
check "the bar leaves the keyboard alone" "$(is test "$("$desk" front)" = com.apple.TextEdit)"
play; sleep 6; picture 5-typing; sleep 6
"$desk" up 59; sleep 5; picture 6-typed
check "bar gone" "$(is test -z "$(window 560)")" "$(window 560)"
echo nothing | pbcopy; "$desk" command 0; "$desk" command 8
text=$(pbpaste); check "typed text" "$(has country "$text")" "$text"
# A shortcut starts nothing
"$desk" down 59; sleep 0.1; "$desk" down 14; "$desk" up 14; sleep 0.7
check "Control and another key starts nothing" "$(is test -z "$(window 560)")"
"$desk" up 59
# Silence
"$desk" down 59; sleep 1; "$desk" up 59; sleep 0.7; picture 7-nothing-said; sleep 3
osascript -e 'tell application "TextEdit" to quit saving no' > /dev/null 2>&1

echo "--- Dictate, in Georgian"
open /Applications/Livena.app; sleep 2
read -ra m <<< "$(window 720)"
at 100 144; at 675 24; at 460 440
play; sleep 6; picture 8-dictating; sleep 6; at 460 440; sleep 3
echo nothing | pbcopy; at 280 455; picture 9-dictated
text=$(pbpaste); check "dictated text" "$(has country "$text")" "$text"
at 100 202; sleep 2; picture 10-voice-typing-page
saved() { python3 -c 'import json,os;print(json.load(open(os.path.expanduser("~/Library/Application Support/ge.livena.desktop/settings.json")))["key"])'; }
at 352 440; "$desk" down 61; sleep 0.6; "$desk" up 61; sleep 0.5; picture 11-picked
check "choose right Option" "$(is test "$(saved)" = 61)" "$(saved)"
check "choosing does not start it" "$(is test -z "$(window 560)")"
at 352 440; "$desk" down 13; "$desk" up 13; sleep 0.5; picture 12-refused
check "a letter is refused" "$(is test "$(saved)" = 61)" "$(saved)"
at 26 24; sleep 1
check "closing hides the window" "$(is test -z "$(window 720)")"
check "and Livena stays" "$(is kill -0 "$pid")"
open /Applications/Livena.app; sleep 2
check "opening it again shows it" "$(is test -n "$(window 720)")"

echo "--- what Livena said"; cat "$out/livena.txt"
ls ~/Library/Logs/DiagnosticReports 2>/dev/null | grep -i livena && cp ~/Library/Logs/DiagnosticReports/Livena* "$out/"
[ ${#failed[@]} = 0 ] || { echo "failed: ${failed[*]}"; exit 1; }
