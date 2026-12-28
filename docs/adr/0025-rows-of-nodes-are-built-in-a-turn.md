# The rows of a List are nodes, built in a turn and each laid out by itself

A List shows records as rows of nodes. The core has the application build those in view and some around them, and destroys the others.

- **A row is a child of the List,** with no node around it. The application cannot put a child into a List: the core takes one while it has a row built, and refuses it at any other time.
- **For the layout around it a List is a leaf:** 240 pixels wide and as high as its rows, but no more than ten of them, as a Table. It must not depend on the rows that there are, or it would change as the user scrolls. As high as all its rows, as a ScrollView is, it would have all of them in view and built. In all else it follows the rules of a vertical ScrollView, also that it is 100 pixels high by nature where it fills its container.
- **Each row has an area of its own,** as wide as the List and as high as every row, whatever it needs or says about its size; a backend has one frame to set and cuts off the rest. Its place is computed in `f64`, so it is exact also at the end of 33,554,432 pixels.
- **The core knows the height of the rows,** on every platform: from its own layout, or by observing the first row with the layout of the platform. It then says it with `Op::SetListRows`, with the number of rows and the place of each child. So a number of rows that is too large is refused before the records change, if the height is known. If it is not yet, the List shows as many as it can, and the error handler is told.
- **Building goes on in the next turn after 64 nodes.** With GTK4 a control takes about 0.13 ms to make, measure and destroy, the library 0.04 ms for a row of three. So a jump to 40 rows of three controls takes 30 ms, but no turn more than about 9. The rows in view come first, and the platform draws in between. The number and not the time decides, so that a test always sees the same. Before the first report of the rows in view, 40 are built at once.
- **The margin** is as many rows as are in view on both sides, at least three, and is filled up when less than half of it is left. A row goes when it is further away than twice that. Both are less than for the texts of a Table, as controls cost more.
- **The core makes a source for each row,** which changes with the record, and releases it with the row. What a binding derives from it ends with the row, so nobody has to clean up.
- **All nodes made while a row is built belong to it,** also a Dialog that is in no other node. If the function fails they are destroyed, and the row stays empty.
- **A row whose record is gone is destroyed before the signals settle,** and what depends on its signal elsewhere, as in a Dialog that is open, ends with it: it keeps its value and never runs again. So nothing computes from a record that is no more, which in C may be memory that is gone.
- **The row with the focus stays,** wherever it is; the core asks the backend for the focus before it destroys a row that is far away. When the focus has gone, the row goes the next time that the List looks after its rows. Behind a Dialog a platform cannot say it, so the core asks right before the batch that puts one in front. No row goes either while an input waits for it: what the user has done counts.
- **No List in a row of a List.** Its position would be lost each time that the row goes, and both would scroll in the same direction. It is refused when it is put in.
- **Only the core changes and releases the signal of a row.** A host that did would leave the row behind its record, and nothing tells a binding when a row ends.

## Considered options

- **A store of unused controls in the backends:** with GTK4 it would save making and destroying, about a third of what a control costs, as it has to be measured again with its new text. It can still come without a change of the API.
- **Rows used again for other records:** what a row holds by itself would turn up at another record.
- **A node of its own around each row:** one more control for each, and one more level for everybody who looks at the tree.
