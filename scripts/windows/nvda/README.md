# The trial with NVDA

`trial.ps1` runs the screen reader [NVDA](https://www.nvaccess.org/) on GitHub's Windows, sends
real keys to programs and writes down what NVDA says after each of them. It is no test: somebody
reads the result. Start it by hand:

```sh
gh workflow run check.yml --ref <branch> -f part=nvda
gh run view <run> --log                  # the transcript, in the step "Try with NVDA"
gh run download <run> -n nvda-trial      # the transcript, the log of NVDA, pictures
```

The script downloads one release of NVDA from nvaccess.org and checks its SHA-256. It makes a
portable copy and runs it with the synthesizer "silence", no update check and the log level 12,
where every utterance stands. NVDA is under GPL-2: it is only used on the runner, and is neither
in the repository nor in the artifact. To take another release, change the version and the sum at
the top of the script; the release notes of NVDA give the sum.

## Steps

`steps.txt` has one step a line: `say <heading>`, `run <program> [arguments]`, `close`,
`key <keys> [xN]`, `type <text>`, `wait <seconds>` and `shot <name>`. Keys are written as
`shift+tab` or `nvda+numpad6`; `nvda` is the Insert key. `> ` lines of the transcript are
utterances, their parts separated by `|`. Keep fields for passwords out of it.

A program that is not in the repository, and steps for it, go in as a zip in Base64. Its files
are in `extra/` on the runner, and files `steps*.txt` in it take the place of `steps.txt`. Python
finds the package `nativane` and its library, which the job builds.

```sh
(cd mine && zip -qr ../mine.zip .)
gh workflow run check.yml --ref <branch> -f part=nvda -f nvda="$(base64 -w0 mine.zip)"
```

Such input is limited to 65,535 characters.

## What was tried

NVDA 2026.3.3 on Windows Server 2025 (build 26100), English, keyboard layout "desktop", with the
keyboard only: the examples `contacts`, `signup`, `progress` and those of the canvas, and small
programs in Python for a List, a Dialog, a Message, groups, a Slider, a ProgressBar, named Tabs,
a sorted Table and disabled controls. Plain programs of Windows with the same controls ran beside
them, to see what is NVDA's or Windows' own. Not tried: braille, speech of a real synthesizer,
the mouse, touch, browse mode, the laptop layout, Narrator and JAWS, and fields for passwords.
