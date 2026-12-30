# The Blood binding is experimental, and has messages in place of handlers

The contract is section 10 of the architecture document; the documentation for an application is in `bindings/blood/nativane.blood`. The proposal with the trials before it is [blood-binding.md](../proposals/blood-binding.md). Written for [Blood](https://github.com/anomalyco/blood) 0.0.28.

## Decisions

**The shape of section 10 holds as far as a language can have it.** All bindings are alike so that who knows one knows the others. A language that cannot keep a function with what it has captured cannot have `on_click(|| count.set(0))`, and a workaround would be no shape that anybody knows, neither from the other bindings nor from the language. So the binding takes what the language offers, and is alike in everything else: the same kinds, properties and events, by the same names, with typed handles that change a node at once.

**Experimental: outside of every gate.** Blood had ten releases in the eight days before this was written, and promises nothing before 1.0. The binding is tested with one version, by `scripts/binding-tests.sh blood`, which no part of `scripts/check.sh` and no job runs. So a new Blood holds up no ticket. Its generated files are checked like all others, since the generator is Rust. The names in the spec need not suit it either.

**An event sends a message.** A closure that captures [cannot be kept yet](https://github.com/anomalyco/blood/blob/dev/docs/features/ownership-spec.md) in Blood, and a function that is kept can call no service, so not the library either. A message is a value and can be kept. [`pkg/ui`](https://github.com/anomalyco/blood/tree/dev/pkg/ui) of Blood does the same, so a programmer knows it. When closures can be kept, handlers can be added next to it.

**`run` lends the library one closure for all callbacks.** Blood allows to pass a closure that captures to a call of C for the time of that call, and `nva_app_run` is one that lasts as long as the application. `bridge.c` keeps the closure for that time and hands every callback to it, with the number that it has as user data. The binding of Go has a bridge in C too.

**The bridge never calls the closure while it runs.** The closure has the state for itself, and Blood does not see that C calls it again: in a trial the state changed under an exclusive borrow, without a word of the compiler. The library calls back within a call for three reasons only, and the bridge has an answer to each. The value of a property that is just bound is set before, so the callback gives none. An error and a number that is released are kept until the closure has returned.

**One state, and one signal for it.** Blood has no garbage collector and no counted references without a word, so a state for each value, which handlers share, has nowhere to live. `Ui` has the state of the application, and a property follows a function of it. After each message all these functions run, and the core shows what is different. `map` and `combine` are plain functions then.

**A function that is kept gets a key.** It captures nothing, so in one of many rows it does not know in which. Therefore `bind_text_for(mut ui, key, f)` and `on_change_for` hand it the key. A key is a text, as for records.

**The row of a List is built by handling a message**, since a function that is kept cannot make nodes. What is bound there follows the signal of the row and not that of the state, so nothing of a row runs once its record is gone.

**An error that stands is told of once.** An error becomes a message, after each message everything is computed, and a value that is still wrong is an error again: without an end. So an error of something computed is told of again only after it was gone. That of a call is told of each time.

**Other threads send through a channel of Blood.** Its tasks end within the scope that starts them, so none can begin in `on` and go on after it. `main` starts them next to `run_with`. The channel is that of the application and not a type of the binding, as Blood shares no type of ours between threads that has one in it. One application of a process has an inbox, for the same reason: a task cannot be given its number later.

**`run` returns what `main` returns,** and says on stderr what was wrong, as in C++ and as `ui.app.run` does. The function that builds the interface cannot fail, so it calls `ui.report`.

## Consequences

- A trap ends the process, also in `on`. Blood cannot catch one.
- `ui.state` in a message that builds a row must not change. Nothing checks that; the change shows after the next message.
- A message has to be `Clone`, as a node may send it many times, and `Portable`, as it may come from another thread.
- The suite for bindings passes without a screen and with GTK, there without the scenario `content`, which needs functions of one platform. `NATIVANE_BINDING_WITHOUT_STATES=1` lets it leave out one mistake, to set a state in a function that computes: that does not compile here.
- The guides in `docs/guides`, the skill and the website do not have it, as an application should not be begun with it yet.
- The records of a Table or a List have no function that finds one by its key, so the library asks for all keys when it looks for one, as for `scroll_to` or a selection. That is slow for very many.
- `blood check` does not find everything in generic code, so the tests build each program.
- It becomes a binding like the others when the conditions in the proposal are met.
