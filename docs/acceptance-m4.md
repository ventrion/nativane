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
| G | no application, see below | 117 | 108 |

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
| G | Python | 140 | 6 | 0 (0) | 0 | none | 0.13 | 17 |
| G | C++ | 205 | 40 | 4 (2) | 167 | 697 | 2.29 | 34 |
| G | Go | 462 | 64 | 12 (1) | 356 | 724 | 3.97 | 42 |

**The run without an application** ended after six steps in the middle of the model's first long thought: the service cut it off after 16,328 tokens, half of what one answer may have, and reported an answer that had ended by itself, with neither text nor call, which the agent takes for the end. That is a fault of the transport, not of the model or of Nativane, and the run is to be repeated. It is counted nowhere below, where 20 applications remain.

## What they show and what not

- All 20 applications that were written start and are operable. Every one of them has its window, its two pages, its table, its menus, its form and its thread, and 17 of them pass 105 checks or more; two pass all 128.
- **10 of the 20 have no mistake but those for which the task is to blame**, two of them none at all. With the sentences of the task made unambiguous, they would be expected to pass everything; that was not tried.
- No failed check was traced to a fault of Nativane.
- **One run for each model and language.** The differences between two cells of the table are not those between two models or two languages: a second run of the same pair can differ by twenty checks. Nothing here ranks them.
- **One task.** It shows what these controls are like to write with, not all of the toolkit: there is no image, no native widget and no second window.
- The judge sees what an application tells of itself. Nobody looked at the windows, and nobody typed.

## The mistakes

Each mistake once, with its kind: the **task** can be read in two ways; the **model** got wrong what the task and the skill say clearly; the **skill** says nothing about it, or misleads; the **API** is easy to use wrongly; **Nativane** is at fault. Most failed checks follow from one early misunderstanding: a file that is wrongly refused fails twelve.

| | Mistake | Kind | Runs |
|---|---|---|---|
| T1 | The numbers of the packets start at 1 again when a file is opened. | task: "N numbers packets from 1 as they are added or read from a file, and is never reused." can be read as "from 1 in each file". | 11 |
| T2 | The first click on the header by which the table is sorted already leaves the order as it is. | task: "at first by name from A to Z. A click on a header sorts by that column, ascending, a second one reverses it" does not say whether the order at the start counts as the first. | 3 |
| T3 | The file says 1 for a packet in the plan, not its count, and a file with a count is refused. | task: "`name;kind;seeds;planned`, where planned is 0 for one not in the plan" never says what it is otherwise. | 4 |
| M1 | `plan-N` numbers the entries of the plan, not the packets. | model | 4 |
| M2 | The line feed at the end of the notes is lost when a file is read, or one is added when it is written. | model | 3 |
| M3 | Descending order also turns round the packets that are equal. | model | 2 |
| M4 | Packets that are added or read are not sorted in. | model: the reference says that records which come later are not sorted in. | 2 |
| M5 | A packet that is in the plan can be added again, as the rule reads a plain list that no signal follows. | model | 1 |
| M6 | The two dialogs for files have no ids. | model | 1 |
| M7 | "Open…" does not ask before unsaved changes are lost. | model | 1 |
| M8 | The Quit item has no id. | model | 1 |
| M9 | A removed packet stays selected. | model: the reference says so of a Table. | 1 |
| M10 | A file with more planned than there are seeds is read. | model | 1 |
| M11 | `enabled(false)` takes the place of the signal that the button followed, which stays disabled. | model: the reference says so. | 1 |
| M12 | A `std::function` that calls itself captures itself by value before it exists, so the handlers that call it fail. | model | 1 |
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
| G C++ | 117 | T1, M2, M3, M8, M9, M10, S1 |
| G Go | 108 | M1, M4 |

Each application was judged three times. All gave the same checks every time but that of D in C++, which does things that C++ leaves undefined: twice 106, once 108.

## What they stumbled over

What cost a model time or code, also where it went well in the end, with the number of the 20 runs that met it.

| What | Runs | What the reference says now |
|---|---|---|
| There is no call that reads all records of a Table, which to save them needs. All 20 either derived a signal to `get` them from or kept a second copy of the data beside the records. | 20 | How to read them, in C++ and Go; Python had it. |
| An action on a node of a page that is not shown, refused as `hidden`. The message said what to do. | 11 | The command that shows the page, in SKILL.md. |
| A start that failed for the code of the model: seven times it did not build, once the interface could not be built. | 8 | See the next rows. |
| A node handle of C++ has no default constructor, so `std::map`'s `[]` and `std::make_shared<nativane::label>()` do not compile, with a page of errors from the headers of the standard library. | 4 of 7 in C++ | That it has none, and what to take. |
| A value computed from something that is not among the inputs of its signal. | 3 | That only the inputs are followed, in SKILL.md and each reference. |
| A key of records that is an `int` member in C++, answered by a page of template errors. | 2 of 7 in C++ | That the member is a `std::string`. |
| Records that were added are not in their place: the application has to sort again. | 2 | That the application sorts again after changes, in SKILL.md. |
| A method that the Records of Go do not have (`All`). | 1 | The row about reading them. |

Nativane printed four errors that a model had to read: one for a `TableRecords` called before its table existed, one for a handler of Go that wrote into a nil map, one for a handler of Python that took a list of paths for a path, and one for a C++ lambda that used what was gone (it had captured by reference, which the reference forbids). Each but the last one led straight to the mistake; the last one said that a handle was that of an effect, which is what memory that is no longer there happened to hold.

Nothing that cost a run time came from the focus, from shortcuts, from the thread and its progress or from the clipboard.

The judge's last check, "no error has been printed", is weaker than its name: it looks for lines that begin with `nativane:`, `Traceback` or `panic:`, and an application that prints its errors with a handler of its own, as the example of the references does, leaves that beginning out. In the runs on Linux the check also did not see what the applications printed. Judged again, so that it could be seen, only one application of the 20 printed anything: that of D in C++, six times `button.on_click: bad_function_call`, the mistake M12, which the check let pass.

## What the skill cannot repair

These would need a change of the API or of what it says at run time, and are not made here:

- A call that reads all records of a Table or a List, in their order. All 20 applications needed one. The call exists since: `all`, in Go `All`.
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

To follow.

## To repeat it

The three applications that are the best of their language are in [docs/acceptance-m4/](acceptance-m4/), as the models left them: [Python](acceptance-m4/app.py) (model C, 128 checks), [C++](acceptance-m4/main.cpp) (model E, 126, the shortest of three with that) and [Go](acceptance-m4/main.go) (model A, 128), with every call of `nativane` and of the start of their runs ([Python](acceptance-m4/python.log), [C++](acceptance-m4/cpp.log), [Go](acceptance-m4/go.log)). On Windows or macOS with Rust, Python 3.11 or later, CMake, Go and a C++ compiler, on Windows also a GCC for Go, from the root of a checkout:

```sh
python docs/acceptance-m4/run.py
```

On a runner of GitHub it took the place of the tests in the job `windows-bindings` of [check.yml](../.github/workflows/check.yml), on a branch, as in [the third milestone](acceptance-m3.md#to-repeat-it).

The runs of the models themselves need the services that offer them, and are not repeatable to the word.

## What was not tried

- **A second run of any pair**, and another task.
- **A repair of the skill against the same models.** What the references say now comes from these runs; whether the next run stumbles less is not known.
- **A look at the windows,** a mouse, a keyboard or a screen reader.
- **Rust and the web:** the models wrote Python, C++ and Go.
