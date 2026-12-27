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

The [judge](acceptance-m2/judge.py) is one script for all three, written before the agents began. It operates the application through `nativane` as a user does. One check of it, for the focus after adding, could not fail at first, as six mistakes put into the Python application have shown; it was repaired, and the numbers above are with the repaired one, which notices all six. The width was not judged: the agents have tried it with another width of the window, and `issues` reported nothing.

No program failed to build or to start, so the references were enough for the signatures. One run per language shows that it can be done, not how often it succeeds.

What they stumbled over:

| Stumble | What comes of it |
|---|---|
| All three: `nativane close main` asks the handler for `close_requested`, as a user does, while the reference says of the method `close` that it does not. The guide does not say what the command does. | The guide says it |
| All three: no command resizes a window, so whether an interface follows a wider window cannot be tried without changing the source | An action `resize`: ticket |
| Go: that a `*State[T]` can be given to `BindText` and the like, and that every `Signal` has `Get`, is not said where the properties are explained | The reference says it |
| Go: whether `Focus` works in the handler that empties the input | The references say it |
| Several applications were running, and one agent had lost the process id of its own | Nothing: the message lists them with their programs, and the command for this trial knew the right one |
