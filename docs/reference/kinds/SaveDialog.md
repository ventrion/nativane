`{do:open}` shows it over a window. The handler of `{on:confirm}` gets the full path; writing is up to the application. It asks before it replaces a file, so the application does not ask again. `file_name` is a name alone, without a folder. It is answered once, and the node is destroyed after the handler.

<!-- only web -->
On the web, where a page never learns a path, this only runs `{on:cancel}`.
<!-- end only -->
