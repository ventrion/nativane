# States in Rust are `Copy` and never freed

This is a decision for the Rust binding only. In Rust, a handle that counts references has to be cloned before each closure that uses it, so an application needed a line such as `let reset = count.clone();` for every further handler. Languages that count references by themselves, or collect garbage, have no such lines and need none of this.

`State<T>`, `Ui` and the typed handles are therefore `Copy`. A state and a `Ui` are references to a box that is leaked on purpose. So a state always has a value, also after the application has ended, and there is no error for one that is gone.

**The price.** Every state costs a little memory until the program ends, also one that was made for a row that is long gone. On a 64-bit target, a `State<bool>` takes about 280 bytes: 160 for its value and handle, which stay until the program ends, and a slot of 120 in the core's table of signals, which the end of the application frees. While that table has room to grow, it is up to 400. So the data of rows belongs in one state for all of them, not in a state that is made again and again for each row. A node is no place for data, as its handle has no way to read a property back. The last value of a state is not dropped either; an application to which that matters sets another one in `on_closed`. Tools that look for memory leaks report the boxes.

**What is still freed.** The end of the application frees the core with all nodes, handlers and derived signals, and the error handler. Errors of later calls are printed. Of each application, less than 1 kB stays.

**Derived signals** (`Signal<T>`, from `map` and `combine`) stay counted and are not `Copy`. A state depends on nothing, so one that nobody uses costs memory but no time. A derived signal that was never freed would stay a dependent of its input, and rows that come and go would make every change of a state of the whole application slower and slower.

## Rejected

- **Handles into an arena with owners**, as in Leptos, Dioxus and Floem. The memory of a row is freed with it, but `get` on a released value has to panic, and this library does not panic.
- **`Copy` for derived signals too**, for the reason above.
- **`use ||` closures** (rust-lang/rust#132290), which clone what they capture. They are the right tool, but experimental in Rust 1.98.1. If they come, nothing here is in their way.
- **Methods that clone inside**, such as an `on_click` that takes the state as an argument. That is another thing to learn for every closure.
