`{do:open}` shows it over a window. The handler of `{on:confirm}` gets full paths; reading and writing is up to the application. `{on:cancel}` runs for everything else that ends the dialog on the user's side. It is answered once, and the node is destroyed after the handler. With `extensions` only files that end in one of them are offered, and without any, all are.

<!-- only web -->
On the web, where a page never learns a path, this only runs `{on:cancel}`.
<!-- end only -->
