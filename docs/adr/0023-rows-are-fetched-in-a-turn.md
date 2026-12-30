# The texts of rows are fetched in a turn, for the rows in view and a margin

The tables of the platforms ask for a text when they draw a row, some of them while they are told of a change. That would run application code while a backend is busy, which rule 2 of section 3 of the architecture document excludes. So the backend reports which rows are in view, and the core fetches the texts in the turn and sends them.

- **The report is a function of the sink, `rows_in_view`, and no input event.** It may follow from `apply` or a new size, like `resize`, and only the last one counts, so dragging a scroll bar asks once in a turn. A report from before the records changed is a range of places, and is cut to the number that there is now.
- **The application is asked right before a batch is sent,** after the signals have settled. So posted callbacks that share a batch share the question.
- **The margin** is as many rows as are in view, above and below, and at least 20. It is three times that in the direction in which the view has moved last. With GTK4 and one margin on both sides, a wheel turned by 1000 steps a second showed rows without texts in 5 to 10 of 140 pictures; now it is one. It is filled up only when less than half of it is left, so most steps of scrolling ask for nothing. Before the first report the first 40 rows count.
- **What is held** beside that: rows that are known already stay, without a gap, as far from the view as three times the margin on both sides. As the larger margin changes its side when the view turns, half a margin of one side would else decide what is dropped from the other, and a view that moves back and forth by a row or a page would ask at every turn for ever, above all one that moves because of its texts. So it asks once in each direction and comes to rest. A Table with 40 rows in view holds at most the texts of 280.
- **`Op::SetRows` carries everything that the backend is to show:** the number, the known rows without a gap, and the selected places. A row that has not changed is the same `Arc`, so a backend finds out without comparing texts what to draw again. The control keeps its position by number.
- **An exchange without an end:** if calls of the core make a backend report again and again, the core stops answering after 8 times for one input or callback, and the application settles. The count starts anew for the next one, as the changes of an application may move the view too, any number of times in a turn. The last report is kept in any case, and answered with the next change. Reports that come later, with a picture, cannot be told from scrolling; they block nothing, as each has a turn of its own. The contract is that texts do not change which rows are in view.
- **A function that panics** leaves its rows empty, and all others that were to be asked for with them. It is not asked again before something changes.
- **The n-th text of a row belongs to the n-th TableColumn,** also if one is invisible. If columns come or go, all texts are fetched again; if they only change places, they are not, and each shows the text of its new place.

## Considered options

- **The direct call while the platform draws:** no row would ever be empty, but application code would run inside `apply`, with places from before a change.
- **An input event for the rows in view:** each one would be handled and answered alone.
- **Only the new rows in the op:** each backend would have to put the pieces together.
