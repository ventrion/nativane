What no kind of node offers, such as a drawing, a video or a browser view, is a widget of the platform in a NativeHost. It is a leaf in the layout. Give it `grow`, or a `width` and a `height`, where the widget has no size of its own. The widget gets the wheel first. An agent sees only its type and frame, unless `kind_name`, `value` and `parts` tell more. It sets a value and clicks on a part only through `{on:set_value}` and `{on:click_part}`, which do what the user does there.

<!-- only typescript -->
There is no function yet that puts a widget into it, so it stays empty.
<!-- end only -->
