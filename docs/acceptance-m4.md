# Acceptance of the fourth milestone

The fourth milestone of Nativane adds the controls with which an application of some size is written: tables, lists, tabs, forms, menus, dialogs, images and the clipboard. This page says what seven language models made of them, which had nothing but the [skill](../skills/nativane/SKILL.md) to learn the toolkit from, and what their mistakes and detours say about the skill and the toolkit. Taken on 2026-12-29 with the revision `72180f38`.

## What was asked

One application in [Python](../bindings/python), [C++](../bindings/cpp) and [Go](../bindings/go) from each model, 21 applications: the seed box of [task.md](acceptance-m4/task.md), a window with a sorted table and a form on one page, a plan with a row of buttons for each entry on another, menus with shortcuts and a context menu, a question before something is lost, a file format of its own with the dialogs to save and open it, the clipboard, and work on a thread that moves a progress bar. The task says what the user sees and does, and gives the ids of the nodes, not their kinds. None of it is in the skill or its examples.

The [judge](acceptance-m4/judge.py) operates a finished application through the command `nativane` and checks 128 things. Each of its eleven groups starts the application anew, so that one fault does not fail all that follows. It was written before the first run, and the models did not know it.

## How the runs were kept apart

Each run was a new session of the coding agent `pi`, with the tools `read`, `bash`, `edit` and `write`, thinking set to medium, no memory, no instructions of the user or the project, and no skills but the folder `skill/`, which was a copy of `skills/nativane`. A run had at most 30 minutes, and nobody helped.

- The agent ran in a sandbox that sees the programs of the system and one folder, `/trial`, with the skill, the task and three commands: build and start, stop, and `nativane`. It had no home, no repository, no judge and no other run, and its shell had no network.
- The three commands were carried out outside of the sandbox, which logged each call with its answer. The application was built and run in a container of its own on a virtual screen, without a network, with GTK4.
- The judge ran afterwards on a copy of the sources.

The sandbox keeps a model from reading; it does not make the models forget what they know from their training. That is little about a toolkit that nobody has published, but it is not nothing for the languages and for user interfaces in general.

## Results

The models, by the letters that this page gives them. The price is that of the list, per million tokens of output.

| Model | What it is |
|---|---|
| A | Closed, in a higher price class (5 to 10 USD) |
| B | Closed, in a higher price class (5 to 10 USD), which thinks long |
| C | Closed, sold as a small model (under 1 USD) |
| D | Closed, a small and fast model for writing code (under 1 USD) |
| E | Closed, sold as a small model (under 1 USD) |
| F | A model offered as a service (1 to 2 USD) |
| G | Open weights, 35 billion parameters, of which 3 billion work on each token (under 1 USD) |

Checks of the judge that passed, of 128, one run each:

| Model | Python | C++ | Go |
|---|---|---|---|
| A | 126 | 126 | 128 |
| B | 126 | 126 | 124 |
| C | 128 | 120 | 124 |
| D | 123 | 106 | 125 |
| E | 101, 19 not reached | 126 | 126 |
| F | 104 | 105 | 103 |
| G | 111 | 117 | 108 |

The runs. A start builds the application and starts it; in brackets how many of them failed. Calls are those of `nativane`, lines those of the application, and tokens all that the model read and wrote, with what it read again from a cache.

| Model | Language | Seconds | Steps | Starts (failed) | Calls | Lines | Tokens (million) | Written (thousand) |
|---|---|---|---|---|---|---|---|---|
| A | Python | 155 | 21 | 1 (0) | 109 | 679 | 0.66 | 16 |
| A | C++ | 192 | 25 | 2 (1) | 121 | 824 | 0.92 | 18 |
| A | Go | 180 | 34 | 2 (1) | 116 | 722 | 1.06 | 16 |
| B | Python | 1092 | 36 | 1 (0) | 269 | 725 | 2.49 | 58 |
| B | C++ | 1209 | 26 | 1 (0) | 264 | 794 | 1.72 | 59 |
| B | Go | 991 | 40 | 2 (0) | 209 | 793 | 2.87 | 58 |
| C | Python | 220 | 39 | 4 (0) | 104 | 385 | 1.50 | 16 |
| C | C++ | 281 | 46 | 6 (1) | 106 | 397 | 2.03 | 19 |
| C | Go | 209 | 45 | 4 (0) | 69 | 563 | 1.36 | 19 |
| D | Python | 199 | 48 | 2 (0) | 60 | 389 | 1.16 | 10 |
| D | C++ | 306 | 44 | 6 (2) | 59 | 539 | 1.90 | 16 |
| D | Go | 206 | 44 | 2 (0) | 51 | 642 | 1.06 | 13 |
| E | Python | 273 | 23 | 2 (0) | 154 | 562 | 1.81 | 43 |
| E | C++ | 322 | 18 | 1 (0) | 120 | 617 | 1.53 | 60 |
| E | Go | 359 | 22 | 4 (1) | 183 | 580 | 2.03 | 64 |
| F | Python | 115 | 21 | 4 (0) | 104 | 349 | 0.71 | 12 |
| F | C++ | 223 | 28 | 6 (3) | 173 | 481 | 1.21 | 16 |
| F | Go | 80 | 26 | 3 (1) | 87 | 661 | 0.97 | 15 |
| G | Python | 398 | 42 | 4 (2) | 210 | 623 | 1.94 | 24 |
| G | C++ | 205 | 40 | 4 (2) | 167 | 697 | 2.29 | 34 |
| G | Go | 462 | 64 | 12 (1) | 356 | 724 | 3.97 | 42 |

The first attempt of G in Python was cut off by the service before there was an application; it was run again, and the tables have that second run.

## What they show and what not

- All 21 applications start and are operable. Every one of them has its window, its two pages, its table, its menus, its form and its thread, and 18 of them pass 105 checks or more; two pass all 128.
- **10 of the 21 have no mistake but those for which the task is to blame**, two of them none at all. With the sentences of the task made unambiguous, they would be expected to pass everything; that was not tried.
- No failed check was traced to a fault of Nativane.
- **One run for each model and language.** The differences between two cells of the table are not those between two models or two languages: a second run of the same pair can differ by twenty checks. Nothing here ranks them.
- **One task.** It shows what these controls are like to write with, not all of the toolkit: there is no image, no native widget and no second window.
- The judge sees what an application tells of itself. Nobody looked at the windows, and nobody typed.

## The mistakes

Each mistake once, with its kind: the **task** can be read in two ways; the **model** got wrong what the task and the skill say clearly; the **skill** says nothing about it, or misleads; the **API** is easy to use wrongly; **Nativane** is at fault. Most failed checks follow from one early misunderstanding: a file that is wrongly refused fails twelve.

| | Mistake | Kind | Runs |
|---|---|---|---|
| T1 | The numbers of the packets start at 1 again when a file is opened. | task: "N numbers packets from 1 as they are added or read from a file, and is never reused." can be read as "from 1 in each file". | 12 |
| T2 | The first click on the header by which the table is sorted already leaves the order as it is. | task: "at first by name from A to Z. A click on a header sorts by that column, ascending, a second one reverses it" does not say whether the order at the start counts as the first. | 3 |
| T3 | The file says 1 for a packet in the plan, not its count, and a file with a count is refused. | task: "`name;kind;seeds;planned`, where planned is 0 for one not in the plan" never says what it is otherwise. | 4 |
| M1 | `plan-N` numbers the entries of the plan, not the packets. | model | 5 |
| M2 | The line feed at the end of the notes is lost when a file is read, or one is added when it is written. | model | 3 |
| M3 | Descending order also turns round the packets that are equal. | model | 2 |
| M4 | Packets that are added or read are not sorted in. | model: the reference says that records which come later are not sorted in. | 2 |
| M5 | A packet that is in the plan can be added again, as the rule reads a plain list that no signal follows. | model | 1 |
| M6 | The two dialogs for files have no ids. | model | 1 |
| M7 | "Open…" does not ask before unsaved changes are lost. | model | 1 |
| M8 | The Quit item has no id. | model | 1 |
| M9 | A removed packet stays selected. | model: the reference says so of a Table. | 1 |
| M10 | A file with more planned than there are seeds is read. | model | 2 |
| M11 | `enabled(false)` takes the place of the signal that the button followed, which stays disabled. | model: the reference says so. | 1 |
| M12 | A `std::function` that calls itself captures itself by value before it exists, so the handlers that call it fail. | model | 1 |
| M13 | Seeds with spaces around them are accepted. | model | 1 |
| M14 | The notes do not take the width of a wider window: they have no `grow` in their Grid. | model: the reference says so. | 1 |
| S1 | A derived signal reads a state that is not one of its inputs, and keeps an old value. | skill: nothing said that only the inputs are followed. | 2 |
| P1 | In C++, `plan.get().begin()` and `plan.get().end()` are of two copies. | API, and the skill did not say that `get` returns a copy. | 1 |

The runs, with the checks that passed. Where a check failed early, a later mistake may be hidden behind it: two more applications start their numbers again at 1 (E in Python, D in C++), which the judge did not get to see.

| Run | Passed | Mistakes |
|---|---|---|
| A Python | 126 | T1 |
| A C++ | 126 | T1 |
| A Go | 128 | none |
| B Python | 126 | T1 |
| B C++ | 126 | T1 |
| B Go | 124 | T1, T2 |
| C Python | 128 | none |
| C C++ | 120 | T1, M4, S1 |
| C Go | 124 | T1, T2 |
| D Python | 123 | T1, M2, M5 |
| D C++ | 106 | T3, M11, M12, P1 |
| D Go | 125 | T1, M2 |
| E Python | 101 | M6 |
| E C++ | 126 | T1 |
| E Go | 126 | T2 |
| F Python | 104 | M1, T3, M3 |
| F C++ | 105 | M1, T3 |
| F Go | 103 | M1, T3, M7 |
| G Python | 111 | T1, M1, M10, M13, M14 |
| G C++ | 117 | T1, M2, M3, M8, M9, M10, S1 |
| G Go | 108 | M1, M4 |

Each application was judged three times. All gave the same checks every time but that of D in C++, which does things that C++ leaves undefined: twice 106, once 108.

## What they stumbled over

What cost a model time or code, also where it went well in the end, with the number of the 21 runs that met it.

| What | Runs | What the reference says now |
|---|---|---|
| There is no call that reads all records of a Table, which to save them needs. All 21 either derived a signal to `get` them from or kept a second copy of the data beside the records. | 21 | The call `all`, which exists since. |
| An action on a node of a page that is not shown, refused as `hidden`. The message said what to do. | 12 | The command that shows the page, in SKILL.md. |
| A start that failed for the code of the model: seven times it did not build, twice the interface could not be built. | 9 | See the next rows. |
| A node handle of C++ has no default constructor, so `std::map`'s `[]` and `std::make_shared<nativane::label>()` do not compile, with a page of errors from the headers of the standard library. | 4 of 7 in C++ | That it has none, and what to take. |
| A value computed from something that is not among the inputs of its signal. | 3 | That only the inputs are followed, in SKILL.md and each reference. |
| A key of records that is an `int` member in C++, answered by a page of template errors. | 2 of 7 in C++ | That the member is a `std::string`. |
| Records that were added are not in their place: the application has to sort again. | 2 | That the application sorts again after changes, in SKILL.md. |
| A method that the Records of Go do not have (`All`). | 1 | The row about reading them. |

Nativane printed four errors that a model had to read: one for a `TableRecords` called before its table existed, one for a handler of Go that wrote into a nil map, one for a handler of Python that took a list of paths for a path, and one for a C++ lambda that used what was gone (it had captured by reference, which the reference forbids). Each but the last one led straight to the mistake; the last one said that a handle was that of an effect, which is what memory that is no longer there happened to hold.

Nothing that cost a run time came from the focus, from shortcuts, from the thread and its progress or from the clipboard.

The judge's last check, "no error has been printed", is weaker than its name: it looks for lines that begin with `nativane:`, `Traceback` or `panic:`, and an application that prints its errors with a handler of its own, as the example of the references does, leaves that beginning out. In the runs on Linux the check also did not see what the applications printed. Judged again, so that it could be seen, only one application of the 21 printed anything: that of D in C++, six times `button.on_click: bad_function_call`, the mistake M12, which the check let pass.

## What the skill cannot repair

These would need a change of the API or of what it says at run time, and are not made here:

- A call that reads all records of a Table or a List, in their order. All 21 applications needed one. The call exists since: `all`, in Go `All`.
- Records that stay sorted: now a record that is added or changed stays where it is.
- A handle of C++ without a node, or a message of the compiler that names the problem, and one for a key of records that is not a text.
- A derived signal that reads a state which is not one of its inputs keeps an old value without a word. An error when it is read so would have named both mistakes S1.
- `set-value` on a Table with a key that no record has is refused with "The platform failed", though the key is what was wrong. The advice under such a refusal no longer says since that the platform failed.

## Windows and macOS

The 13 applications with 120 checks or more ran unchanged on Windows and macOS, with the same judge. **On both systems every application passed exactly the checks that it passed on Linux, and failed the same ones with the same names:** 1,664 checks on each system, without a difference. No application ended by itself with an error. These runs found no fault of Nativane on either system.

| Run | Linux, GTK4 | Windows, Win32 | macOS, AppKit |
|---|---|---|---|
| A Python, C++, Go | 126, 126, 128 | 126, 126, 128 | 126, 126, 128 |
| B Python, C++, Go | 126, 126, 124 | 126, 126, 124 | 126, 126, 124 |
| C Python, C++, Go | 128, 120, 124 | 128, 120, 124 | 128, 120, 124 |
| D Python, Go | 123, 125 | 123, 125 | 123, 125 |
| E C++, Go | 126, 126 | 126, 126 | 126, 126 |

The applications were built and started by [run.py](acceptance-m4/run.py), which takes the place of the scripts of Linux through the variable `NATIVANE_JUDGE_APP` of the judge. What it builds differs from system to system, the sources do not.

The run on Windows was on a runner of GitHub with Windows Server 2025 (10.0.26100), with MSVC 19.52, rustc 1.98 and the Python, Go and GCC of the runner's image: [run 52575947869](https://github.com/ventrion/nativane/actions/runs/52575947869). The run on macOS was on a MacBook Pro with an M2 Pro and macOS 27.3, with AppleClang 21, Python 3.14.3, Go 1.26.3 and rustc 1.94.1, with the windows behind those of other applications and a clipboard of their own (`NATIVANE_BACKGROUND=1`). The library of Nativane was a release build on both.

## Measurements

As for the [third milestone](acceptance-m3.md#measurements), with [the same program](../scripts/measure/): the example `counter` in each language and an empty window of the system, all release builds with inspection, started in turns in 11 rounds. Startup is the median of 10 runs (minimum–maximum) after one that is not counted, up to the first answer of `tree`; memory is read 2 s after that. New beside them is the address book, the example [`contacts`](../crates/nativane/examples/contacts.rs) in Rust, with its table, tabs, menus and pictures, as an application of some size. Taken with the revision `2b4c4381`, which is later than that of the trial.

The numbers of the three tables and the sizes of the libraries are in [measurements.json](acceptance-m4/measurements.json) too, which `scripts/measure/` writes in this form.

### Windows

A runner of GitHub, a virtual machine: Intel Xeon Platinum 8573C, 4 logical processors, Windows Server 2025 (10.0.26100), rustc 1.98.1, MSVC 19.52, Python 3.12.10, Go 1.26.12 ([run 52627450623](https://github.com/ventrion/nativane/actions/runs/52627450623)). The processors were 2 % busy before the first start and 5 % after the last one.

| Program | Startup (ms) | Private working set (MiB) | Private bytes (MiB) | Program (bytes) | Program, without symbols |
|---|---|---|---|---|---|
| `counter`, Rust | 68 (65–73) | 1.7 | 2.4 | 2,964,992 | |
| `counter`, C++ | 68 (63–70) | 1.8 | 2.4 | 49,152 | |
| `counter`, Python | 121 (119–197) | 9.0 | 10.6 | 810 (the script) | |
| `counter`, Go | 70 (64–80) | 2.6 | 13.6 | 4,003,563 | 1,960,960 |
| `contacts`, Rust | 101 (96–132) | 2.4 | 3.1 | 3,347,456 | |
| empty window | 45 (41–49) | 1.1 | 1.6 | 11,776 | |

`nativane_ffi.dll` is 4,678,656 bytes, the Python package 440,157.

### macOS

The MacBook Pro of the third milestone: M2 Pro, 10 logical processors, macOS 27.3, rustc 1.94.1, AppleClang 21, Python 3.14.6, Go 1.26.3. Unlike then, the screen was not locked and the machine was in use; the windows stayed behind the others. The 1-minute load was 3.9 before the first start and 3.0 after the last one.

| Program | Startup (ms) | Physical footprint (MiB) | Program (bytes) | Program, without symbols |
|---|---|---|---|---|
| `counter`, Rust | 431 (383–529) | 19.6 | 3,486,064 | 2,776,992 |
| `counter`, C++ | 441 (419–515) | 19.5 | 91,608 | 74,600 |
| `counter`, Python | 589 (507–870) | 28.5 | 810 (the script) | |
| `counter`, Go | 426 (398–626) | 21.3 | 2,875,922 | 2,722,584 |
| `contacts`, Rust | 499 (465–562) | 27.4 | 3,877,392 | 3,080,896 |
| empty window | 388 (373–501) | 15.0 | 52,488 | 51,464 |

`libnativane_ffi.dylib` is 4,459,632 bytes, 3,646,792 without symbols, the Python package 440,157.

### Linux

The machine and the container of the [second milestone](acceptance-m2.md#measurements): Ampere Neoverse-N1 (aarch64, 4 cores), GTK 4.18, a virtual display that renders in software, rustc 1.98.1, g++ 14.2, Python 3.13.5, Go 1.24.4. No check of the project ran beside it; the 1-minute load was 1.7 before the first series and between 0.5 and 1.2 before the others.

| Program | Startup (ms) | PSS (MiB) | Private (MiB) | Program (bytes) | Program, stripped |
|---|---|---|---|---|---|
| `counter`, Rust | 102 (100–102) | 69.3 | 53.1 | 4,055,256 | 2,626,456 |
| `counter`, C++ | 101 (98–104) | 69.9 | 53.7 | 93,776 | 69,000 |
| `counter`, Python | 128 (126–133) | 77.9 | 59.8 | 810 (the script) | |
| `counter`, Go | 104 (102–115) | 73.6 | 57.4 | 2,513,088 | 1,684,032 |
| `contacts`, Rust | 133 (131–139) | 77.4 | 61.0 | 4,556,240 | 2,954,136 |
| empty GTK window | 97 (96–100) | 63.6 | 47.6 | 582,384 | 398,040 |

`libnativane_ffi.so` is 5,291,824 bytes, 3,543,728 stripped, the Python package 440,157.

### What the milestone has cost

The third milestone beside the fourth. On macOS both were built and measured on the same day, in turns, two times each, the third from its revision `3eafb4cf`; the two numbers of a cell are the two times. On Windows the numbers of the third milestone are those of [its page](acceptance-m3.md#windows), from a runner with another processor (AMD EPYC 7763), so a small difference there says nothing.

| `counter` | macOS, third | macOS, fourth | Windows, third | Windows, fourth |
|---|---|---|---|---|
| Startup, Rust (ms) | 416, 425 | 424, 428 | 72 | 68 |
| Startup, C++ | 420, 422 | 433, 423 | 71 | 68 |
| Startup, Python | 541, 549 | 580, 564 | 117 | 121 |
| Startup, Go | 414, 410 | 414, 428 | 74 | 70 |
| Startup, empty window | 389, 398 | 393, 382 | 47 | 45 |
| Memory, Rust (MiB) | 19.3, 19.2 | 19.6, 19.4 | 1.7 | 1.7 |
| Memory, C++ | 19.3, 19.4 | 19.7, 19.4 | 1.7 | 1.8 |
| Memory, Python | 26.8, 26.9 | 28.3, 28.2 | 8.1 | 9.0 |
| Memory, Go | 20.9, 20.9 | 21.2, 21.1 | 2.5 | 2.6 |
| Program, Rust (bytes) | 1,787,536 | **3,486,064** | 1,411,584 | **2,964,992** |
| Program, C++ | 91,080 | 91,608 | 47,104 | 49,152 |
| Program, Go | 2,852,930 | 2,875,922 | 3,920,386 | 4,003,563 |
| Library of the C ABI | 2,101,504 | **4,459,632** | 1,972,224 | **4,678,656** |
| Python package | 176,110 | **440,157** | 174,701 | **440,157** |

**Start and memory have not grown by a fifth anywhere. Size has grown by far more.** The counter in Rust, which uses nothing that is new, is twice as large, and so is the library that C++, Python and Go need: 2.0 times on macOS and 2.1 on Windows for the program, 2.1 and 2.4 times for the library, 2.5 times for the Python package. On Linux, where the last numbers are those of the second milestone, the program went from 1,979,768 to 4,055,256 bytes and the library from 2,420,952 to 5,291,824.

**On the web it counts the most.** The counter that a visitor of [the project's page](https://nativane.dev/) downloads, built and compressed as the page does it, has gone from 117 KB to 306 KB, the module from 266 KB to 758 KB. A ticket is filed for it.

The times for macOS on the page of the third milestone are lower, 366 to 384 ms, and its Python took 22.4 MiB. That is the machine as it was that day, not the toolkit: the empty window took 13 % longer than then in the first measurement above, and the third milestone's own build takes today what the table says, also the 26.8 MiB with Python. What changed there was not looked for.

## To repeat it

The three applications that are the best of their language are in [docs/acceptance-m4/](acceptance-m4/), as the models left them: [Python](acceptance-m4/app.py) (model C, 128 checks), [C++](acceptance-m4/main.cpp) (model E, 126, the shortest of three with that) and [Go](acceptance-m4/main.go) (model A, 128), with every call of `nativane` and of the start of their runs ([Python](acceptance-m4/python.log), [C++](acceptance-m4/cpp.log), [Go](acceptance-m4/go.log)). On Windows or macOS with Rust, Python 3.11 or later, CMake, Go and a C++ compiler, on Windows also a GCC for Go, from the root of a checkout:

```sh
python docs/acceptance-m4/run.py
```

On a runner of GitHub it took the place of the tests in the job `windows-bindings` of [check.yml](../.github/workflows/check.yml), on a branch, as in [the third milestone](acceptance-m3.md#to-repeat-it).

The measurements, on a machine at rest:

```sh
python scripts/measure/native.py                        # Windows and macOS
scripts/measure/run.sh bindings <baseline project>      # GTK4, see the script
```

On Windows the first of these took the place of the tests in the same way. For the third milestone beside the fourth, the same script was run from a checkout of the third's revision as well, with a `CARGO_TARGET_DIR` of its own. The web download is that of the counter built with `opt-level = "z"`, LTO, one codegen unit and stripped symbols, then `wasm-bindgen --target web`, both files compressed with `gzip -6`.

The runs of the models themselves need the services that offer them, and are not repeatable to the word.

## What was not tried

- **A second run of any pair**, and another task.
- **A repair of the skill against the same models.** What the references say now comes from these runs; whether the next run stumbles less is not known. Nor did a model have `all`.
- **A look at the windows,** a mouse, a keyboard or a screen reader. The list below is for that on macOS.
- **Rust and the web:** the models wrote Python, C++ and Go.
- **The measurements** have no real computer with Windows or Linux, no graphics card on Linux, no application of some size in C++, Python or Go, and no start or memory of the web.

What the backends themselves leave untried is in [ADR 0017](adr/0017-win32-backend.md#what-was-not-tried) and [ADR 0018](adr/0018-appkit-backend.md#what-was-not-tried).

## To be tried by hand on a Mac whose screen is not locked

About 15 minutes. From the root of a checkout, with Rust, `cargo run --release -p nativane --example contacts` opens an address book with three people.

1. **Headers.** Click "City", then "Name". The rows sort by that column from A to Z and its header shows an arrow; a second click changes nothing, as this example sorts one way.
2. **Selection.** Click a row: it has the accent colour. Click a window of another application: the row turns grey, and coloured again on the way back.
3. **Keys of a long table.** Press Command+N about twenty times, so that the table can scroll, and click a row. Home and End (Fn with Left or Right) show the first and the last rows, Page Up and Page Down (Fn with Up or Down) scroll by a page. The chosen row stays chosen.
4. **Double click.** Double-click a row: the caret is in the field "Name".
5. **Context menu.** Open it on a row that is not selected: with a right click, again holding the button and releasing on "Delete", and again with Control and a click. Each time that row is selected first and the menu stays until you choose or leave it. "Delete" removes that one person: the count below the table goes down by one. A right click in the field "Name" offers Cut, Copy and Paste.
6. **Menu bar.** After the menu of the application, which has "Quit", come "File" (New Person, Open…, Save), "Edit" (Cut, Copy, Paste, Delete Person) and "Window", with no line at the edge of a menu. After a click on a row, the Delete key removes that person once.
7. **A question and the dialogs for files.** Change a name; the title says "(changed)". Press Command+O: a sheet asks "Save the changes?", with "Save" in the accent colour. Escape closes it and nothing changes. Press Command+S: the save panel suggests `contacts.book`; save it to the Desktop, and the title is the name of the file. Change a name, press Command+O, click "Don't save" and choose the file: the saved name is back.
8. **Keyboard navigation.** Switch it on in System Settings, under Keyboard, and start the application again. Change a name, press Command+O, press Tab until "Cancel" has the ring, then Space once: the sheet closes at this first press. Choose a person and press Tab until the row of tabs has the ring: Left and Right show the page beside, Home and End the first and the last. Switch the setting off again.
9. **VoiceOver** (Command+F5). In "Reach by", each option says its place, as in "1 of 3", and so does each tab. A sheet is announced with its question.
10. **Input method and rich text,** on the page "Notes". With a Chinese, Japanese or Korean input method, if one is set up: the candidates appear at the caret, and Return takes one without starting a new line. Copy some bold text in TextEdit and paste it: only the text arrives.
11. **The question about pasting.** Run `cargo build --release -p nativane-ffi`, then, with Python 3.11 or later, `NATIVANE_LIBRARY=target/release/libnativane_ffi.dylib PYTHONPATH=bindings/python/src python3 docs/acceptance-m4/app.py`. Copy a text in another application, and on the page "Plan" click "Paste into notes": the text is added to the notes. A newer macOS may ask first whether the application may read it; after a no, nothing changes and the application goes on.
