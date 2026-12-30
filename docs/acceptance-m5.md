# Acceptance of the fifth milestone

The fifth milestone lets an application go beyond what the kinds of node offer. This page records its trials with language models. It begins with that of the skill: installing it with one command, and building a control of one's own with it. Taken on 2026-12-30 with the revision `4f3041b0`, and the repeated runs with `99462f66`, on Linux with GTK4.

## The skill and the command

### What was asked

Two tasks, written as a user writes them, each with a [judge](acceptance-m5/judge_todo.py) that operates the finished program:

- **[A to-do list](acceptance-m5/task-todo.md)** with a choice of what is shown, in an empty project (a git repository with a line in its README). The command `nativane` was on the path and the library set up. The prompt named neither the skill nor its folder. The judge has 32 checks, one of them that only the reference of the language is installed.
- **[A level](acceptance-m5/task-level.md)**: a bar of ten segments, set by dragging and with the arrow keys, which no kind offers. The project had the skill installed. The [judge](acceptance-m5/judge_level.py) has 39 checks: pictures at several values, Tab, the arrow keys, the mouse through the X server, a screen reader over AT-SPI, Reset, the disabled state and the processor time at rest.

Both judges were written before the first run. A solution of our own passes each ([todo.py](acceptance-m5/todo.py), [level.py](acceptance-m5/level.py)); a level whose drawing does not follow, which has another name for screen readers and a timer that never ends failed 9 checks.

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
- The guide has no dragging. It would be a part more for each platform and language.
- Keys and pointer for a `NativeHost` through the inspection, or a way to test them that the skill shows.
- Not tried: Rust, Windows, macOS and the browser, dark colours of the models' controls, a second run of any pair, and the plugin of Claude Code from GitHub. One of the three models is not a small one.
