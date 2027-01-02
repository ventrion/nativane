#!/usr/bin/env bash
# A trial with VoiceOver, the screen reader of macOS, that a person carries out.
# start.sh [--check] [part]; see scripts/macos/voiceover/README.md.
# It writes only into its own folder and changes no setting.
set -u

here=$(cd "$(dirname "$0")" && pwd) || exit 1
bin=$here/bin
answers=$here/answers.txt
check=
first=1

for argument in "$@"; do
    case $argument in
        --check) check=1 ;;
        [1-9]) first=$argument ;;
        *) echo "usage: start.sh [--check] [part]" >&2; exit 2 ;;
    esac
done
[ -n "$check" ] && answers=$here/check-answers.txt

say() { printf '%s\n' "$@"; }

note() { printf '%s\n' "$*" >>"$answers" || exit 1; }

# pause <text>: waits for Return.
pause() {
    [ -n "$check" ] && return
    printf '\n%s ' "$1"
    read -r _ || exit 0
}

# ask <number> <question>: one key, y, n or s.
ask() {
    local key
    printf '\n%s  %s\n' "$1" "$2"
    if [ -n "$check" ]; then
        key=s
    else
        while true; do
            printf '     y = yes, n = no, s = skip: '
            read -r -s -n 1 key || exit 0
            case $key in
                y | Y) key=y; break ;;
                n | N) key=n; break ;;
                s | S) key=s; break ;;
            esac
            printf '\n'
        done
    fi
    case $key in
        y) say yes; note "$1 yes   $2" ;;
        n) say no; note "$1 no    $2" ;;
        s) say skipped; note "$1 skip  $2" ;;
    esac
}

remark() {
    local line=
    printf '\n%s\n' "Anything else? Said twice, wrong, strange, missing?"
    if [ -z "$check" ]; then
        printf 'One line, or just Return: '
        read -r line || line=
    fi
    if [ -n "$line" ]; then
        note "     note: $line"
    fi
}

# run <program>: until its window is closed.
run() {
    local program=$bin/$1 pid tries=0
    if [ -n "$check" ]; then
        NATIVANE_BACKGROUND=1 NATIVANE_INSPECT=1 perl -e 'alarm 30; exec @ARGV' "$program" &
        pid=$!
        until "$bin/nativane" --pid "$pid" tree >/dev/null 2>&1; do
            tries=$((tries + 1))
            if [ "$tries" -gt 50 ] || ! kill -0 "$pid" 2>/dev/null; then
                echo "check: $1 did not answer" >&2
                kill "$pid" 2>/dev/null
                exit 1
            fi
            sleep 0.2
        done
        "$bin/nativane" --pid "$pid" close main || exit 1
        wait "$pid" || { echo "check: $1 did not end well" >&2; exit 1; }
        say "check: $1 started and closed"
    else
        # Control and C ends the program, not this script.
        trap 'true' INT
        env -u NATIVANE_BACKGROUND "$program" || say "(The program ended with an error.)"
        trap - INT
    fi
}

# begin <number> <title> <program>: fails if the program is not there.
begin() {
    say "" "============================================================"
    say "PART $1 of $parts: $2"
    say "============================================================"
    if [ ! -x "$bin/$3" ]; then
        say "The program $3 is not here. This part is left out."
        [ -n "$check" ] && missing="$missing $3"
        return 1
    fi
    note "" "--- part $1: $2 ($(date '+%Y-%m-%d %H:%M'))"
}

# then_run <program>: after the instructions.
then_run() {
    say "" "When you are done, close the window with the red button" \
        "at its top left. Then answer here in the Terminal."
    pause "Press Return to start the program."
    run "$1"
}

part1() {
    begin 1 "A small form" signup || return 0
    say "" "Do this:" \
        " a) The cursor is in the field. Listen. Type: Bo" \
        " b) Press VO+Right until you reach the button 'Sign up'." \
        "    Listen to what is said at the button." \
        " c) Press VO+Left to 'I accept the terms'. Press VO+Space." \
        " d) Press VO+Right to 'Sign up'. Press VO+Space." \
        "    A text 'Welcome, Bo!' appears. Wait 3 seconds." \
        "" "You should hear, about:" \
        " a) 'Name, edit text'      b) 'Sign up, dimmed, button'" \
        " c) 'checked'              d) perhaps nothing of 'Welcome'"
    then_run signup
    ask 1.1 "Was the field called 'Name'?"
    ask 1.2 "Was 'Sign up' said to be dimmed (or unavailable)?"
    ask 1.3 "Did VoiceOver say 'Welcome, Bo!' by itself?"
    remark
}

part2() {
    begin 2 "A table, fields, radio buttons, tabs" contacts || return 0
    say "" "Do this:" \
        " a) The table 'People' has the focus. Listen." \
        "    Press VO+Shift+Down to go into it. Press Down arrow." \
        " b) Click with the mouse into the field next to 'Name'." \
        " c) Press VO+Right until you hear 'Email' (a radio button)." \
        "    If you hear 'Reach by, group', go in: VO+Shift+Down." \
        " d) Press VO+Shift+Up twice, then VO+Left until you hear" \
        "    'tab group'; go in with VO+Shift+Down to 'Details'." \
        "    Or click the tab 'Details' with the mouse." \
        "" "You should hear, about:" \
        " a) 'People, table', then 'Ada Lovelace, London, row 1 of 3'" \
        " b) 'Name, Ada Lovelace, edit text'" \
        " c) 'Reach by', 'Email, selected, radio button, 1 of 3'" \
        " d) 'Details, selected, tab, 1 of 3'"
    then_run contacts
    ask 2.1 "Did you hear the table's name, 'People'?"
    ask 2.2 "Did you hear the place of the row, such as '1 of 3'?"
    ask 2.3 "Did the field say its name 'Name' and what is in it?"
    ask 2.4 "Did you hear 'Reach by' at the radio buttons?"
    ask 2.5 "Did you hear '1 of 3' at 'Email'?"
    ask 2.6 "Did the tab say that it is a tab and that it is 1 of 3?"
    remark
}

part3() {
    begin 3 "A button that disables itself" progress || return 0
    say "" "Do this:" \
        " a) Press VO+Right until you hear the button 'Start'." \
        " b) Press VO+Space. The button turns grey for 2 seconds," \
        "    and a text counts up to 'Done'. Do not press anything." \
        " c) After 'Done' press VO+F3 (on a MacBook VO+Fn+F3):" \
        "    it says where VoiceOver is." \
        "" "You should hear, about:" \
        " b) 'dimmed', and perhaps nothing of '5 %' ... 'Done'" \
        " c) 'Start, button' (it was there before)"
    then_run progress
    ask 3.1 "When you pressed Start, did you hear 'dimmed' or so?"
    ask 3.2 "Did VoiceOver say the numbers or 'Done' by itself?"
    ask 3.3 "Was VoiceOver still at 'Start' after the work?"
    remark
}

part4() {
    begin 4 "A dialog, a warning and a long list" vo_dialogs || return 0
    say "" "Do this:" \
        " a) Press VO+Left until 'Settings...'. Press VO+Space." \
        "    Listen for 5 seconds." \
        " b) In the dialog, press VO+Right through all of it to" \
        "    'Close'. Press VO+Space. Then press VO+F3." \
        " c) Press VO+Right to 'Warn...', press VO+Space. Listen." \
        "    Then go to 'Keep' and press VO+Space." \
        " d) Go on with VO+Right to the list 'Tasks'. Go in with" \
        "    VO+Shift+Down and press VO+Down a few times." \
        "" "You should hear, about:" \
        " a) 'Settings, sheet', 'Number, abc, edit text'," \
        "    'Only digits are allowed' (may come after a moment)" \
        " b) back at 'Settings..., button'" \
        " c) 'Discard the changes? They cannot be brought back.'" \
        " d) 'Tasks, table, 100 rows', 'File 3, checkbox, row 3 of 100'"
    then_run vo_dialogs
    ask 4.1 "Did you hear that a dialog (or sheet) 'Settings' opened?"
    ask 4.2 "Without searching: 'These settings apply at once'?"
    ask 4.3 "At the field: did you hear 'Only digits are allowed'?"
    ask 4.4 "Was anything in the dialog said twice?"
    ask 4.5 "After 'Close': were you at 'Settings...' again?"
    ask 4.6 "Warning: did you hear 'They cannot be brought back'?"
    ask 4.7 "In the list: did you hear a place, such as '3 of 100'?"
    remark
}

part5() {
    begin 5 "Five stars that the program draws itself" stars || return 0
    say "" "Do this:" \
        " a) Press VO+Right until you hear 'Rating'." \
        "    Go in with VO+Shift+Down (perhaps twice)." \
        " b) Press VO+Right to '4 stars'. Press VO+Space." \
        "" "You should hear, about:" \
        " a) 'Rating, radio group'" \
        " b) '4 stars, radio button, 4 of 5', then 'selected'"
    then_run stars
    ask 5.1 "Did you hear the name 'Rating'?"
    ask 5.2 "At '4 stars': did you hear '4 of 5'?"
    ask 5.3 "After VO+Space: did you hear that it is selected?"
    remark
}

# A file next to this one may add parts: it defines more functions `part6`, ...
[ -f "$here/extra.sh" ] && . "$here/extra.sh"
parts=5
while type "part$((parts + 1))" >/dev/null 2>&1; do parts=$((parts + 1)); done
missing=
[ -x "$bin/nativane" ] || [ -z "$check" ] || { echo "check: $bin/nativane is not there" >&2; exit 1; }

if [ "$first" -eq 1 ]; then
    say "A TRIAL WITH VOICEOVER, about 10 minutes, with sound." \
        "This script changes nothing but files in its own folder:" \
        "your answers go to answers.txt there. No setting is changed." \
        "" "VoiceOver, the screen reader of macOS:" \
        "  On and off:  Command+F5 (on a MacBook maybe with Fn too)," \
        "               or hold Command and press Touch ID 3 times." \
        "  If a window asks what to do, choose to use VoiceOver." \
        "  'VO' below:  hold Control and Option." \
        "  Be quiet:    press Control." \
        "  Stop it all: Command+F5. Control+C here ends a program." \
        "" "  VO+Right / VO+Left   next / previous thing" \
        "  VO+Space             press it" \
        "  VO+Shift+Down / Up   go into / out of a group or table" \
        "  If plain arrow keys act oddly: press Left and Right at" \
        "  the same time, until you hear that Quick Nav is off." \
        "" "VoiceOver's words differ a little between versions, and are" \
        "translated if your Mac is not in English." \
        "Answer what you heard. There is no wrong answer." \
        "Keep this Terminal beside the program's window." \
        "To go on later: start.sh 4 (or any part)."
    pause "Switch VoiceOver on (Command+F5), then press Return."
fi

part=$first
while [ "$part" -le "$parts" ]; do
    "part$part"
    part=$((part + 1))
done

say "" "Done. Switch VoiceOver off with Command+F5." \
    "Your answers are in:" "  $answers"
if [ -n "$missing" ]; then
    echo "check: programs are missing:$missing" >&2
    exit 1
fi
