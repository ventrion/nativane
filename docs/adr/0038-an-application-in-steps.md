# An application can run in steps, for a program that has a loop

Node has a loop on its only thread, and so has every platform. The binding for TypeScript needs both ([the proposal](../proposals/typescript-binding.md) has the trials). The contract is in section 3 of the architecture document, "Steps", and in section 8, `nva_app_step`.

## Decisions

**The program drives the loop of the platform, and not the other way round.** A `run` that does not return could serve the loop of Node from within that of the platform. In a trial it did, and timers ran, but no promise went on before `run` had returned: JavaScript runs them when no function of its own is under way, and `run` is one. So `run` has to return, and the loop below everything is that of Node.

**The step is in the backends, and not in the addon.** The loops of ours do more than to hand out events: on Windows they find the keys of Dialogs, the shortcuts and Tab, on macOS the turn has its place before the loop sleeps, and GTK has its work at the end. An addon with loops of its own would be a copy of these for each platform, and every binding of such a language would need one.

**It is not `nva_app_start`.** That is for a part of a program that has windows, so it leaves alone what belongs to such a program: the default `GApplication`, the awareness of the scale of the thread, the Dock and the menu bar. A program in Node has none of these, and needs them from us. With `nva_app_start` and a loop in the addon, its windows would be blurred on Windows, and on macOS they would not come to the front.

**One function, which also begins and ends.** The program would have to call three in the right order otherwise. The first step does what `nva_app_run` does before its loop, and after the last one everything is released.

**1, 0 or an error.** `nva_app_has` answers in the same way. An error at the end is that of `nva_app_run`, so a binding treats both alike. That a refused call looks like the end is no danger for a binding, which makes none: what is refused is a step within a callback, on another thread, or after the end.

**A step does not wait after a turn.** Who posts a task from a thread wants the program to go on, which watches its files and sockets there. So no function for waking is needed: an empty task does it. With 10,000 tasks of 20 µs waiting, the timers of Node were 3.4 ms late on average, as a turn has 8 ms for them and the step returns after it.

**`run` and the step are the same code.** In the headless backend and on Windows, `run` is one step after the other. On macOS both are the function that the tests of the backend have used from the beginning to wait for something: it runs `NSApplication` until a condition holds, which is looked at whenever the loop is about to sleep. The first trial took single events with `nextEventMatchingMask` instead. It worked, but a turn does not end that wait, so it had to post an empty event after each, and `NSApplication` does not run then, which others may ask. winit also [runs `NSApplication` again and again](https://github.com/rust-windowing/winit/blob/v0.30.12/src/platform_impl/macos/event_loop.rs) for this.

**GTK4 is the exception.** `g_application_run` cannot be left and entered again: [at its end](https://gitlab.gnome.org/GNOME/glib/-/blob/2.84.0/gio/gapplication.c) it takes the application off the session bus. So the steps go round the main context themselves. But only that function emits `shutdown`, with which GTK leaves the clipboard to others, and leaves the bus without a warning. So it is called once at the end, and ended while it activates the application, before it comes to its loop.

**That it is enough for now is not the end.** To end the loop, the backend for macOS closes a menu that is open, as the loop of the menu would go on, and it lets go of what the user drags. A step is left after each turn, and a turn may come from a clock or a download. So it is left only where the loop of `NSApplication` itself goes on, and a menu stays open whatever changes behind it. Nor is it left within a turn: a handler may run a loop in the same mode, which would take the event that ends the step, and the step would sleep on. For the same reason both are asked apart whether somebody else has stopped `NSApplication`: that ends the application also if a turn has just run.

**One event ends a step on macOS.** `NSApplication` looks only after an event whether it was stopped, so the step sends an empty one. Another loop can take it, and then the step has to send another. It does so if it has not ended after 100 ms, and at once if somebody else had stopped `NSApplication`, who may have sent none. The first version sent one whenever the loop was about to sleep. But macOS 26 can go round more than a hundred times before it hands the event out, and each new one had it go round once more. Hundreds of them waited in front of the next click, and in the tests a context menu did not open within 10 seconds. `run` sends no more than `NSApplication::stop` needs, as before.

## Consequences

- Each program in C for the tests that runs an application does so a second time in steps, with `NATIVANE_TEST_STEPS=1`, and so do the tests of the backend for macOS that run one to its end. On Windows and without a screen `run` is made of steps. So a Dialog, a menu, a shortcut and the inspection are tested in both ways.
- While a menu is open or a border is dragged, macOS and Windows do not return, and the loop of the program stands still. That is so with every loop around one of these. The binding has to do something about it, with posted tasks.
- A backend for a platform without a loop that can be left, such as a browser, has no steps.
