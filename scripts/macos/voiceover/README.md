# The trial with VoiceOver

`start.sh` leads a person through a trial with VoiceOver, the screen reader of macOS. For each
part it says what to do and what should be heard, starts a program, and asks afterwards whether
it was so. It takes about 10 minutes, with sound. It does not switch VoiceOver on: the person
does, with Command and F5. It is no test: somebody reads `answers.txt`.

It needs no permission, installs nothing and changes no setting, and it writes only into its own
folder. Put it there with the programs, from the root of the repository:

```sh
cargo build -p nativane --features inspect --example signup --example contacts --example progress
cargo build -p nativane-canvas --features nativane --example stars
cargo build -p nativane-cli
mkdir -p target/voiceover/bin
cp scripts/macos/voiceover/start.sh target/voiceover/
cp target/debug/examples/{signup,contacts,progress,stars} target/debug/nativane target/voiceover/bin/
target/voiceover/start.sh --check   # without VoiceOver, and nothing comes to the front
target/voiceover/start.sh           # the trial; `start.sh 4` begins at part 4
```

Part 4 needs a program `vo_dialogs` in `bin/` that is not in the repository: a window with the
buttons "Settings…" (a Dialog with a text and a field "Number" whose error is its
`accessible_description`) and "Warn…" (a Message with the buttons "Discard" and "Keep"), and a
List "Tasks" of 100 Checkboxes. Without it the part is left out, and `--check` says so and fails.
A file `extra.sh` beside the script can add parts, as functions `part6` and on.

What should be heard is taken from what AppKit tells of these programs. VoiceOver's own words
differ between versions of macOS and are in the language of the system.
