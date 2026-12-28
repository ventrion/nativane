# Containers that scroll: the layouts agree, and the application asks for a node, not for a position

The contract is in sections 3, 5 and 7 of the architecture document. Tabs, Table and List are built on this.

## The layout

**A ScrollView that fills its container along its own axis is not measured by its content.** Its natural size there is 100 pixels. Whether it fills it, the direction of the container decides: along the main axis `grow`, across it `stretch`. Flexbox shares what is missing by the size of the content, so of two panels in a window of 640 x 480, one with 200 lines and one with 5, the second got 16 pixels where its title and its button need 40, and next to a list of 4,000,000 pixels every neighbour gets nothing. With a fixed size the containers around need no exception: their own smallest size counts the title, the button and these 100 pixels, in CSS as in the core. Now both views in that window are 192 pixels high, whatever is in them.

- **100 and not 0,** so that a view can be seen in a window without a height and in the smallest one.
- **`stretch` and not only `grow`:** a list at the side of a Row has a `width` and no `grow`, which would make it wider. Of two such Rows below each other, the one with less in it got 18 pixels. And in a Row without `stretch`, nothing gives a vertical view a height, whatever its `grow`: it is as high as its content, like any child there.
- **Not as an explicit `width` or `height`** in CSS, which would switch off `stretch`. The natural size comes from what scrolls in the view: its `flex-basis` for a height, and for a width `contain-intrinsic-width`.

**Any other ScrollView has a smallest size of 0 along its axis, and the containers around a vertical one too.** The first is what CSS does with `min-height: auto` where something scrolls. It does not do the second, so a scrolling list in a Column in a Column makes both as high as all of its content, and nothing scrolls until somebody writes `min-height: 0` in the right places. Every web developer meets this once, and a coding agent would meet it each time. So each node with a vertical ScrollView in it counts as one that can get lower. On the web that is one rule with `:has()`.

- **What it costs:** where several such containers share a height, one may get lower than its other children need, and these stick out over its neighbours. The smallest height of the window does not prevent that: it is a total, and `shrink` shares by the size of the content. It is still better than a window as high as all that scrolls. That height is a computation of our own, in which what scrolls needs nothing, because CSS has no `min-content` height.
- **A precise smallest height** for these containers, which the core could compute, was the alternative. No CSS says it, so the browser would lay out differently.

**A horizontal one that does not fill its container has the `min-content` width 0.** Otherwise it would be as wide as its content in a Column with `align` start, which is the default, and never scroll. CSS has no word for that either; a grid with the column `minmax(0, 1fr)` has this width and keeps the natural one.

**The room of the bar is kept always,** with `scrollbar-gutter: stable` for the vertical bar and `overflow-x: scroll` for the horizontal one, where the gutter has no effect. There the browser shows an empty bar, on systems with bars that take room.

**`insets(node)`** is what the control of a container keeps for itself at its edges. It is a question of its own and not a part of `measure`, which is about leaves, and it does not depend on the size of the node or its content, so no layout has to run twice. For Tabs it will be the row of tabs at the top.

**Checked** with the random trees of `compare.js`, which have ScrollViews in both directions, that fill their container or not, and at any depth, with bars of 12 pixels: 12,000 trees agree in Chromium, the smallest size of the window included, and 6,000 in Firefox, there with a padding in place of the bar, as its bars take no room under test.

## The position

**`scroll_into_view()` on every node that can be in a ScrollView.** It covers what programs do: show the field with the mistake, or the last line of a log. The position as a property was the alternative. It would cause a turn for each step of the wheel, and what the application sets would fight with what the user does.

- **At the end of the turn, after the focus and what that causes,** so that a node can be shown as soon as it is made, and an explicit wish wins over what the focus shows.
- **No further than needed,** as `block: "nearest"` in a browser. One function in the core computes it for all backends (`positions_to_show`), from the frames, because GTK has not allocated them yet at the end of a turn.
- **Without an animation:** an agent would otherwise see frames on their way.
- **The position is a number of pixels** that stays when the content changes. Browsers move it to hold what is in view in its place (`overflow-anchor`), and forget it when an element is hidden or moved; the web backend switches the first off and restores the second.

## GTK

- **The content may be as large as it likes.** The limit of 8,192 pixels is about windows, their pictures and controls that draw themselves. With GTK 4.18 on X11, a `GtkViewport` with a content of 100,000 pixels draws the controls at its end with the renderers for cairo and OpenGL, at scale 1 and 2, and one with 2,000,000 at scale 2. A test clicks on a button below 3,000,000 pixels. Wayland and Vulkan were not tried. So Column, Row and Label have limits of their own there. Rows of a List can therefore lie at their real places.
- **`scroll-to-focus` of the viewport is off.** It goes by where the widgets were allocated last, and moves with an animation. The backend scrolls by the frames when the focus of the window changes, unless it has moved the focus itself.
- **A `GtkScrolledWindow` in which nothing takes the focus takes it itself** from Tab, so that the keys scroll it. Browsers do the same. For the application and the inspection nobody has the focus then.

## Win32 and AppKit

What they do is in ADRs [0017](0017-win32-backend.md) and [0018](0018-appkit-backend.md). Both keep all controls of a window side by side, and those in a ScrollView side by side in that. So a control that moves into or out of one gets another parent, for which both platforms take the focus away. The state that stays is the same as in any other move.

**Which keys scroll is the platform's business,** as with the other controls that its users know. The contract promises only that Tab and `scroll_into_view` bring a node into view, that a view in which nothing takes the focus can be reached and scrolled with the keyboard, and that a control that uses a key keeps it.

**A Label ends** at the largest size of a control, 16,384 pixels on Windows and 10,000 points on macOS, about 600 lines, also in a ScrollView. GTK has an exception for it. A long log is a Column with several Labels, or later a List.

## Kinds that a platform does not have yet

`unfinished` in the API spec names them. While ScrollView was built, it was unfinished on Windows and macOS. A list in each backend was the alternative, but the suites, the C tests and the check before the merge need it too, and none of them can ask every backend. The place stays empty because a control in a ScrollView that does not cut it off would lie over others.
