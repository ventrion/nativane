# The TypeScript binding runs in the loop of Node, in steps

The contract is section 10 of the architecture document, and section 3 says what a step is (ADR 0038). The trials before this are in the [proposal](../proposals/typescript-binding.md); the code is `bindings/typescript/native/loop.c`.

JavaScript has one thread, and Node has its loop, libuv, on it. The platform has one on the same thread. Only one of them can wait.

## Decisions

**`run` gives a promise, and Node keeps its loop.** A `run` that blocks would be like that of the other languages, and the platform could even drive libuv from within. But no promise goes on before such a `run` returns, as Node runs what follows an `await` only between its own callbacks. So no handler could await anything.

**A step runs where Node would wait.** libuv calls the addon before it waits (`uv_prepare_t`). The step then waits for the platform, for as long as libuv would have waited (`uv_backend_timeout`). Meanwhile a thread of the addon, the watcher, waits for what libuv waits for (`uv_backend_fd`) and ends the step with an empty task of `nva_app_post`. Electron does it in a similar way. So nothing is polled: an application that does nothing uses 0.5 ms of CPU in two seconds.

**While Node has something to do at once, a step runs every 4 ms at most.** Otherwise each round of Node has one. A round of Node takes 2 µs and a step 70 µs without a screen, and up to some ms on macOS, so a program that computes in small pieces with `setImmediate` would be thirty times slower. With the limit it does 169,000 rounds in 500 ms, and 217,000 without an application.

**Node goes on while the platform runs a loop of its own.** With a menu open, or the border of a window in the user's hand, the step does not return. Turns run all the same. When a step has been due for 8 ms, the watcher posts a task that has libuv do its waiting work from within, without waiting itself, and for 4 ms at most if more comes up at once. After that it posts the next one as soon as libuv has something to do again. What a handler begins in that loop, such as a timer, is something else to wait for, so the watcher is told after each handler. libuv [says](https://docs.libuv.org/en/v1.x/loop.html#c.uv_run) that `uv_run` must not be called from a callback, which this does, as the step runs in one. We do it all the same, because a download that stops while a menu is open is worse. It is never nested, and no JavaScript is under way then. The watcher cannot tell such a loop from a step that takes long for another reason, such as the first picture of a window, so it can happen then too, which does no harm. `tests/nested.ts` has a platform run such a loop.

On Windows a round of Node takes about 16 ms then. The backend runs its turns with a timer in a loop that is not its own, so that they do not hold up what the user does, and Windows gives it no shorter one. Reading a file, which takes four rounds, is that much slower while a menu is open.

**Where the watcher cannot know what libuv waits for, a step takes 16 ms at most.** Windows is the weak place: libuv has no function there for the port that it waits for. The addon reads it from the structure of the loop, as Electron does. The place of that field could change with a later libuv. So at the first `run` the addon tries it with a loop of its own: the structure must have the size that the header says, and a message that libuv sends to that loop must arrive at the port. If not, the addon does without, which works, but reading a file takes 60 ms and not 0.3.

**The watcher on Windows sleeps until the next step.** The port lets one thread at a time run that has taken something from it. If the watcher is awake while libuv looks, libuv finds nothing, and the process goes round without end. And what the watcher takes from the port it puts back, as the port tells of each thing once.

**The watcher on macOS has a timer that is marked as critical** (`NOTE_CRITICAL`). macOS puts others off by 10 ms and more to save power. In the trial a `fetch` that takes 20 ms came about 35 ms late without it, and 4 ms with it.

**Each thread of Node has a driver of its own.** A worker loads the addon for itself, has a loop, and can have applications where the platform allows that: with GTK if no other thread has used it before, and on macOS never. When Node takes the environment of a worker down, the driver ends its watcher, destroys its applications and closes its handles. Without that, Node ends the whole process with a failed assertion, "uv_loop_close() while having open handles".

**Several applications on a thread take turns.** All get a step, and only the first waits, as on a platform a step of one runs the turns of all. Without a screen each has a loop of its own, so there the first waits for 10 ms at most.

**Ctrl-C calls `quit`.** Node ends the process at once if nobody listens, and then no handler of `closed` could save anything. So the binding listens from the first `run` until the last application has ended. The promise is fulfilled, the program goes on after it, and its exit code is 130, as a shell expects, if it sets no other. A second Ctrl-C ends the process, in case something keeps the application from ending. If the program listens for it too, the binding does nothing, as Node leaves it to whoever listens.

**The function that builds the interface cannot be `async`.** What it makes after its first `await` would come after the interface is shown.

## Consequences

- Node promises that an addon with Node-API works with later versions. For libuv that holds only within a major version of Node. So the tests have to run with each new version of Node before the binding names it.
- Bun has none of these functions of libuv. Deno was not tried.
- What the tests cannot show is a real menu and a real drag. They have the platform run such a loop instead.
