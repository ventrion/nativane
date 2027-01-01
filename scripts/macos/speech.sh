#!/usr/bin/env bash
# Whether a page in the browser view can hear the user, in an application that is allowed to
# use the microphone and to recognise speech. Only then does WebKit ask the library. To allow
# that, this writes into the database of macOS for permissions, so it runs only on a Mac of
# GitHub, which is thrown away afterwards.
set -euo pipefail

if [[ ${GITHUB_ACTIONS:-} != true || $(uname) != Darwin ]]; then
    echo "scripts/macos/speech.sh runs only on a Mac of GitHub" >&2
    exit 2
fi
cd "$(dirname "$0")/../.."
name=a_page_cannot_hear_the_user
id=dev.nativane.test.speech
out=$(mktemp -d)
app=$out/Speech.app

program=$(cargo test --locked -p nativane-browser --test engine --no-run --message-format=json \
    | python3 -I -c '
import json, sys
for line in sys.stdin:
    made = json.loads(line)
    if made.get("executable") and made["target"]["name"] == "engine":
        print(made["executable"])')
mkdir -p "$app/Contents/MacOS"
cp "$program" "$app/Contents/MacOS/speech"
plist=(-c "Add :CFBundleIdentifier string $id" -c "Add :CFBundleExecutable string speech"
    -c "Add :CFBundlePackageType string APPL"
    -c "Add :NSMicrophoneUsageDescription string A test"
    -c "Add :NSSpeechRecognitionUsageDescription string A test"
    # The server of the test has no certificate.
    -c "Add :NSAppTransportSecurity dict"
    -c "Add :NSAppTransportSecurity:NSAllowsArbitraryLoads bool true")
/usr/libexec/PlistBuddy "${plist[@]}" "$app/Contents/Info.plist" > /dev/null
codesign --sign - --force "$app"
for service in Microphone SpeechRecognition; do
    sqlite3 "$HOME/Library/Application Support/com.apple.TCC/TCC.db" "
        INSERT OR REPLACE INTO access (service, client, client_type, auth_value, auth_reason,
            auth_version, indirect_object_identifier, flags)
        VALUES ('kTCCService$service', '$id', 0, 2, 4, 1, 'UNUSED', 0);"
done
killall tccd || true

# `open` makes it an application of its own, whose permissions count, and not those of the
# shell. It does not tell how that has ended. The two names have the program run this test
# itself, and not in another one, for whose window macOS would not draw.
open -W --stdout "$out/out" --stderr "$out/err" --env CI=true --env NATIVANE_BACKGROUND=1 \
    --env NATIVANE_BROWSER_HOME=1 --env NATIVANE_BROWSER_CASE="$name" "$app" &
opened=$!
(sleep 240 && pkill -f "$app/Contents/MacOS/speech") &
limit=$!
wait "$opened" || true
kill "$limit" 2> /dev/null || true
cat "$out/out" "$out/err"
if ! grep -q "^  refused each time" "$out/out"; then
    echo "a page can hear the user, or it was not possible to try" >&2
    exit 1
fi
