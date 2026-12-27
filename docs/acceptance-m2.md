# Acceptance of the second milestone

Is the toolkit usable from other languages by somebody who does not know it? Taken on 2026-12-27, one run per language.

## The task for the agents

Three new sessions of a small language model, one each for Python, C++ and Go. Each got the folder [skills/nativane](../skills/nativane/SKILL.md), a [description in words](acceptance-m2/task.md) of an application for the expenses of a trip, and three commands: one that builds and starts the application on a virtual screen with GTK4, one that stops it, and `nativane`. They were not to read anything else, and did not know how the result would be judged. The application is not in the guide: inputs that are checked, sums to the cent, undo in the old order, a rate that a thread fetches, and a question before the window closes.

## The agents' runs

| | Python | C++ | Go |
|---|---|---|---|
| Checks of the judge that passed | 73 of 73 | 73 of 73 | 73 of 73 |
| Time of the agent, from its task to its report | 2:45 | 3:13 | 2:53 |
| Steps of the agent (tool calls) | 18 | 12 | 23 |
| Starts of the application, of which failed | 6, none | 7, none | 3, none |
| Calls of `nativane` | 197 | 129 | 179 |
| Lines written | [250](acceptance-m2/app.py) | [295](acceptance-m2/main.cpp) | [301](acceptance-m2/main.go) |
| Everything they typed, and the answers | [log](acceptance-m2/python.log) | [log](acceptance-m2/cpp.log) | [log](acceptance-m2/go.log) |

The [judge](acceptance-m2/judge.py) is one script for all three, written before the agents began. It operates the application through `nativane` as a user does. For [the third milestone](acceptance-m3.md) it got one variable, by which it is told how to start and stop an application on another system; its checks and expected values are unchanged. One check of it, for the focus after adding, could not fail at first, as six mistakes put into the Python application have shown; it was repaired, and the numbers above are with the repaired one, which notices all six. The width was not judged: the agents have tried it with another width of the window, and `issues` reported nothing.

No program failed to build or to start, so the references were enough for the signatures. One run per language shows that it can be done, not how often it succeeds.

What they stumbled over:

| Stumble | What comes of it |
|---|---|
| All three: `nativane close main` asks the handler for `close_requested`, as a user does, while the reference says of the method `close` that it does not. The guide does not say what the command does. | The guide says it |
| All three: no command resizes a window, so whether an interface follows a wider window cannot be tried without changing the source | The action `resize`, which the agents of this trial did not have yet |
| Go: that a `*State[T]` can be given to `BindText` and the like, and that every `Signal` has `Get`, is not said where the properties are explained | The reference says it |
| Go: whether `Focus` works in the handler that empties the input | The references say it |
| Several applications were running, and one agent had lost the process id of its own | Nothing: the message lists them with their programs, and the command for this trial knew the right one |

## Measurements

Taken on 2026-12-27 of the example `counter` in each language on an Ampere Neoverse-N1 (aarch64, 4 cores) with Linux 6.12, in the container of `scripts/check.sh`: GTK 4.18 (Debian trixie), rustc 1.98.1, g++ 14.2, Python 3.13.5 and Go 1.24.4. The virtual display renders in software, as in [the first milestone](acceptance-m1.md#measurements). All are release builds with inspection, started with `NATIVANE_INSPECT=1`; the library of the C ABI has its default features. The 1-minute load was 1.45 before the first series and between 0.92 and 2.21 before the others. To repeat them:

```sh
scripts/measure/run.sh bindings /path/to/baseline
```

| `counter` in | Startup (ms) | PSS (MiB) | Private (MiB) | Program (bytes) | Program, stripped |
|---|---|---|---|---|---|
| Rust | 122 (115–171) | 71.5 | 53.0 | 1,979,768 | 1,315,568 |
| C++ | 119 (115–152) | 71.8 | 53.4 | 93,608 | 68,992 |
| Python | 125 (123–138) | 79.1 | 58.6 | 810 (the script) | |
| Go | 117 (114–121) | 75.6 | 57.1 | 2,495,184 | 1,683,776 |
| empty GTK window (`baseline`) | 110 (108–117) | 66.8 | 48.6 | 582,384 | 398,040 |

C++, Python and Go need `libnativane_ffi.so` besides their program: 2,420,952 bytes, 1,643,024 stripped. The Python package, its `.py` files and `py.typed` without tests and caches, is 162,688 bytes. The sizes do not include GTK, the interpreter of Python or the system's libraries.

- **Startup and memory** are defined as in the first milestone: median of 10 runs (minimum–maximum) after one that is not counted, from the start of the process to the first answer of `tree`; memory 2 s after that. The baseline has no inspection and ends at its first painted frame, so a difference of a few milliseconds says nothing.
- **Python** compiled its files in the run that is not counted, and read them from that cache afterwards.

