# What the function of a signal reads has to be one of its inputs

A derived signal is computed again when one of its named inputs has changed (ADR 0005). If its function reads another state with `get`, the signal keeps an old value, and nothing says so. Three of 21 programs written by language models had this fault. So the bindings report such a read as an error, with the line that made the signal: "this state is read but is no input: name it with `combine`". The contract is section 10 of the architecture document.

- **Functions that compute a signal** are those given to `map` and `combine`, of a signal or of records. What they read is `get` of a state or a signal, and `get` and `all` of records.
- **Only a direct read of an input is allowed,** also if the signal that is read is computed from the inputs alone. That one would never be out of date, but the rule stays one sentence, and naming it costs nothing.
- **The signal has the value that was computed,** and the program goes on, so that a mistake in one line shows no empty window. While the interface is built it is an error like any other, and `run` returns it.
- **Each line is told of once,** for the life of the application, not each signal and not each turn. Every row of a List makes its signals anew, so the same mistake would otherwise be told of for each row that comes into view. If two signals are made in one line, the second is told of when the first is repaired; in Rust and C++ the column tells them apart.
- **The bindings do this, not the core.** The value of a signal is in the host language, and most reads never reach the core: `get` of a state in Python asks it nothing. So C gets nothing, as a program there reads its own variables, and the C ABI stays as it is.
- **It costs** a look at an empty list for a `get` in a handler. While a signal is computed it is a comparison with at most two inputs, whatever the number of records.

**Selected records.** Reading records counts, so a list on the left with the details on the right needs a right way: `selected` takes the signal of the chosen keys and gives the records. They are not compared, as for the signal of a row: a record may have been changed in place, and not every type can be compared. So the signal counts as changed with each change of a record, except that nothing selected stays nothing. What `map` makes of it is compared as always.

## Consequences

- It is a break: a program that did this has an error now, and does not start if the read is made while the interface is built.
- A function may still use a variable of the program that changes, and no binding can notice that.
- A state of another application, which only a program with several has, is not noticed either. It cannot be an input at all.
- In Python, a finalizer that the collector happens to run while a signal is computed counts as a part of its function, so what it reads is reported as that of the function.
- In Python, code that two `exec` calls compile from strings shares the name of its file, so the same line in both counts as one line.

## Considered options

- **Following every read by itself,** as ADR 0005 has decided against: it needs the same knowledge of who reads, but behaves differently in each language as soon as a read depends on a condition.
- **An error when compiling.** Rust, C++ and Go cannot see what a function captures, except by refusing all handles there, which would also refuse `get` of an input and nodes that are made in a function. Python has no such step.
- **The same error for the texts of a Table.** The function given to `records` of a Table may read a state, as its documentation says: it is no signal, there is no place to name an input, and the application calls `records` again when the state changes. A List has signals for that, and its row function only builds. The functions that make a key and an order run within the call.
