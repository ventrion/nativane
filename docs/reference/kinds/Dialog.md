Ask for anything with a Dialog: give it one child and `{do:open}` it over the window, its owner, which the user cannot operate meanwhile. What follows belongs into the handlers of its buttons, which call `{do:close}`. A Button with `primary` is the one that Enter presses. It closes on request as a Window does, so `{on:close_requested}` decides if it has a handler.

<!-- only macos -->
On macOS it has no title bar: its title is a line above its child.
<!-- end only -->

<!-- only web -->
It has no title bar in a browser either.
<!-- end only -->
