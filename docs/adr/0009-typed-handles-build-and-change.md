# Bindings have one typed handle per widget kind, which builds and changes the node

A call such as `ui.label().text("a")` makes the node at once and returns a typed handle, and the same methods change it later. We considered two alternatives. With separate builder types, every property has two names, one for building and one for changing, and an application needs a way to get from the builder to the node. With descriptions that are compared with the last ones, as in React, the application writes no changes at all, but every binding needs the comparison and rules for the identity of nodes, although the core already has signals for exactly the changes that depend on state.

The consequence is that an application holds clones of handles and states in its handlers. In Rust that costs a line for each clone. In return there is one obvious way to do each thing, in all languages the same.

Methods collect their errors instead of returning them, because a check in every line would hide the interface. A property that is bound to a signal always has the signal's value after a turn, also after the user has edited it. So the application's state is the only truth, and an application that forgets to take an edit over sees that at once, not later as a difference between its state and the screen.
