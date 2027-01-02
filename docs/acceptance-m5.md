# Acceptance of the fifth milestone

The fifth milestone lets an application go beyond what the kinds of node offer. This page records its trials with language models. It begins with that of the skill: installing it with one command, and building a control of one's own with it. Taken on 2026-12-30 with the revision `4f3041b0`, and the repeated runs with `99462f66`, on Linux with GTK4.

## The skill and the command

### What was asked

Two tasks, written as a user writes them, each with a [judge](acceptance-m5/judge_todo.py) that operates the finished program:

- **[A to-do list](acceptance-m5/task-todo.md)** with a choice of what is shown, in an empty project (a git repository with a line in its README). The command `nativane` was on the path and the library set up. The prompt named neither the skill nor its folder. The judge has 32 checks, one of them that only the reference of the language is installed.
- **[A level](acceptance-m5/task-level.md)**: a bar of ten segments, set by dragging and with the arrow keys, which no kind offers. The project had the skill installed. The [judge](acceptance-m5/judge_level.py) has 39 checks: pictures at several values, Tab, the arrow keys, the mouse through the X server, a screen reader over AT-SPI, Reset, the disabled state and the processor time at rest.

Both judges were written before the first run. A solution of our own passes each ([todo.py](acceptance-m5/todo.py), [level.py](acceptance-m5/level.py)); a level whose drawing does not follow, which has another name for screen readers and a timer that never ends fails 8 checks.

The runs were kept apart [as for the fourth milestone](acceptance-m4.md#how-the-runs-were-kept-apart), with these differences: the folder was the project itself, the commands were `nativane`, `app-start` and `app-stop` on the path, `nativane skill` was carried out in a container that sees only the project, and for the level `pi` was given the installed skill, as an agent that reads `.agents/skills` has it. A run had 30 minutes, at most two ran at a time, and nobody helped.

The models, by the letters of [the fourth milestone](acceptance-m4.md#results): A (closed, of a higher price class, not a small one), C (closed, sold as a small model) and G (open weights, 35 billion parameters).

### Results

Checks that passed, one run each:

| Task | Model | Python | C++ | Go |
|---|---|---|---|---|
| Level, of 39 | A | 39 | 39 | 39 |
| Level, of 39 | C | 39 | 39 | 39 |
| Level, of 39 | G | 39 | 21, crashed | 36 |
| To-do list, of 32 | A | | 31 | |
| To-do list, of 32 | C | 31 | | |
| To-do list, of 32 | G | | | 31 |

Three of the level's results (A in C++, C in C++ and Go) are those of the judge after a correction: it took the first node with the name for the control, which in these programs was the host.

| Task | Model | Language | Seconds | Starts (failed) | Calls of `nativane` |
|---|---|---|---|---|---|
| Level | A | Python | 143 | 1 (0) | 18 |
| Level | A | C++ | 105 | 1 (0) | 20 |
| Level | A | Go | 153 | 1 (0) | 32 |
| Level | C | Python | 131 | 2 (0) | 20 |
| Level | C | C++ | 134 | 2 (0) | 29 |
| Level | C | Go | 177 | 3 (1) | 36 |
| Level | G | Python | 241 | 16 (2) | 43 |
| Level | G | C++ | 240 | 12 (8) | 27 |
| Level | G | Go | 694 | 11 (6) | 70 |
| To-do list | A | C++ | 94 | 1 (0) | 37 |
| To-do list | C | Python | 58 | 3 (2) | 31 |
| To-do list | G | Go | 44 | 3 (2) | 35 |

All three found `nativane skill install` by themselves, installed it and built an application that does all the task says. All nine runs of the level read `own-control-<language>.md`.

### What they stumbled over

- **All four references were installed** (A, C, G, every run of the to-do list, and again in all three repeated runs). In an empty project no file shows a language, so the command installs all, and none of the models gave `--language`, though the help says what it does. The command now ends with how to keep one. The repeated runs saw the line and went on: it changed nothing. An agent reads only the reference of its language, so the cost is room on the disk.
- **A name on the host as well as on the control** (A in C++, C in C++ and Go): a screen reader meets it twice. The guide said to name the control and not the host; it now also says not to give the host an `accessible_label`. Not repeated, as the programs are right.
- **Dragging** (G, all three languages): the guide shows a click, no drag. G tried the signal `motion` on a click gesture (Python, repaired by itself), connected a variable instead of the function of the same name, which crashes at the first movement of the mouse (C++), and declared `drag-update` with the wrong arguments (Go). A and C wrote a working drag from what they know.
- **An agent cannot try the input of its own control.** `nativane` has no key and no pointer for a `NativeHost`. No model operated its control with the mouse; some said so, G built a self-test that called its handlers, which passed in the program that crashes and in the one that drags wrongly.

### What was repaired

- The line of `nativane skill install` about one language.
- The sentence of the guide about the name of the host.

### What stays open

- Whether `nativane skill install` should ask for `--language` where no file shows one, instead of installing all. It would change what [ADR 0032](adr/0032-the-command-installs-the-skill.md) says.
- The guide has no code for dragging, only a sentence for GTK4. It would be a part more for each platform and language.
- Not tried: Rust, Windows, macOS and the browser, dark colours of the models' controls, and a second run of a pair but for [the level](#the-level-again-with-a-pointer-and-keys-for-the-agent). One of the three models is not a small one.

## The level again, with a pointer and keys for the agent

Since the first trial an agent can try a control of its own: `press`, `drag`, `hover`, `wheel`, `key` and `type`, and the skill has a section on it. Taken on 2027-01-02 with the revision `54f43813`, on Linux with GTK4.

### What was asked

First, the C++ program of G that had crashed at the first movement of the mouse, built with the library of that revision. `nativane drag level 2,5 150,5` ends it, with the exit code 3 and this message:

> nativane: drag on level: the application closed the connection before it answered: it may have ended. An action may still have taken effect. (unexpected end of file)

The program itself printed nothing. The skill tells to read its stderr in that case.

Then the level, with the same task, judge and way of keeping the runs apart: G three times in each of Python, C++ and Go, C once in each. One run says little, and three still say not much.

### Results

Of the calls of `nativane`, "new" are those of `press`, `drag`, `hover` (`h`), `key` and, in no run, `wheel` and `type`. "Refused" counts the new ones: `d` the node was disabled, mostly on purpose to try Lock; `f` the focus was not in the host; `n` `key` for another node; `o` another reason. "Found" says whether the run saw a wrong handler of its own by the new commands and repaired it.

| Model | Language | Checks of 39 | Seconds | Starts (failed) | Calls of `nativane` | New: press, drag, key | Refused | Found |
|---|---|---|---|---|---|---|---|---|
| G | Python | 36 | 198 | 12 (1) | 73 | 2, 7, 5 | 1 d, 1 f | yes |
| G | Python | 36 | 198 | 9 (0) | 118 | 12, 13, 15 | 1 d, 3 f, 1 n, 1 o | yes |
| G | Python | 39 | 451 | 25 (3) | 100 | 3, 8, 15 | 1 d, 3 n | yes |
| G | C++ | 33 | 278 | 21 (7) | 162 | 7, 4, 20 | 2 d, 3 f, 1 n, 1 o | no |
| G | C++ | 39 | 252 | 5 (4) | 38 | 2, 3, 3 | 1 d | no |
| G | C++ | 39 | 186 | 8 (4) | 82 | 5, 2, 6 | 3 d, 1 f | no |
| G | Go | 39 | 246 | 10 (8) | 68 | 5, 5, 17 | 2 d, 1 f, 1 o | yes |
| G | Go | 39 | 341 | 13 (8) | 67 | 4, 12, 10 | 1 d, 2 n | yes |
| G | Go | 39 | 230 | 21 (9) | 92 | 14, 6, 8 | 1 d, 4 o | yes |
| C | Python | 39 | 115 | 1 (0) | 28 | 2, 2, 2 | 1 d | no |
| C | C++ | 38 | 187 | 3 (1) | 120 | 0, 8, 18 | 9 f, 4 o | yes |
| C | Go | 38 | 174 | 5 (3) | 36 | 1, 1, 6 | 1 d, 1 f | no |
| G, repeated | Python | 39 | 198 | 14 (1) | 128 | 7, 35, 10, 1 h | 2 d, 1 n, 9 o | yes |
| G, repeated | Python | 39 | 99 | 5 (0) | 35 | 2, 2, 5 | 1 d, 1 o | no |

The other reasons: a place outside the host, a part that there is none of, a widget that took no input, a command line that was wrong, and an application that was not running.

All used `press` or `drag`; none took `click` where it meant `press`. Five also called `click` on a part of the level, which runs the application's handler for the part; one of them did so to tell its control from its handler.

What was wrong at the end:

- **A screen reader got no value** (G, Python, twice): the class did not implement `Gtk.AccessibleRange`. No command of `nativane` shows that: `node` gives the value of the host, which the application says itself. With the interface added by us, the first of the two passes all 39 checks.
- **The level did not stop at the ends** (G, C++): a place beside the bar left the value as it was. A `drag` past an end would have shown it; the run dragged only within.
- **A press on a segment chose another** (C, Go): the bar was drawn narrower than the widget. A `press` on a drawn segment and a picture would have shown it.
- **Lock did not disable the host** (C, C++), only the widget in it, which a screen reader was not told. `tree` shows it.

### What they stumbled over

- **The value for a screen reader** in Python, two runs of three. The section of the guide on screen readers did not name the interface.
- **The drag of GTK4** (G, in three Python and two Go runs of the first twelve): the arguments of `GtkGestureDrag`, which give how far the pointer is from where it was pressed. `drag` showed it, and all repaired it. In the first trial this was left wrong or crashed.
- **Tab with `key` on a button or a checkbox**, four runs of the first twelve: they wanted to see Tab come into the control. That is refused, and the message names what the node has instead.
- **Keys without the focus.** The message says what to do, and they did it.

### What was repaired

- The guide says that the class needs `GtkAccessibleRange`, and that nothing says so when it is missing. Both repeated runs in Python, whose skill had this sentence, implement it.
- The skill says that `key` cannot try that Tab comes into the control from a node of Nativane. One of the repeated runs still tried it.
- The skill says how to try the ends: a `drag` may leave the host, with `--` before a place that starts with `-`. The repeated runs had a first form of this sentence, which wrongly said that every place outside is refused; the text as it is now was not tried.
- The guide says what the signals of `GtkGestureDrag` give. Not tried with a model.

### What stays open

- What a screen reader gets from a control of one's own cannot be tried with `nativane`.
- Nor can Tab into it from a node of Nativane.
- A place that starts with `-` needs `--` on the command line, where `wheel` takes `-3` without.
- A program that the drag crashes in C++ may leave nothing in its output.
- `wheel` and `type` were never used, and `hover` once: the task asks for neither a wheel nor text.
