`{set:width}` and `{set:height}` are the first size of its content, not a limit: a window is never smaller than its content needs, it grows when content is added, and the user can resize it. It takes one child, usually a Column, and any number of Menus besides. Without a handler for `{on:close_requested}` it closes when the user asks; with one it stays open until the handler calls `{do:close}`. The application ends when its last window closes.

<!-- only web -->
In a browser the page gives the window its size.
<!-- end only -->
