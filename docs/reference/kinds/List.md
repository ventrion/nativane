Nothing in it can be selected; a row has buttons instead. The function of `{do:rows}` builds the row of one record and returns its node, which may have others in it; it gets a signal of the record, which changes with it. It runs once each time a row is built, for those in view and some around them, and again for one that comes back after scrolling. It changes nothing: making a state and changing records are errors there. What it makes, such as handlers and signals with all that they capture, goes with the row. If it fails, the row stays empty and the error goes where those of handlers go.

<!-- only rust -->
The signal of the record is a `Signal<T>`.
<!-- end only -->

<!-- only cpp -->
The signal of the record is a `nativane::signal<T>`.
<!-- end only -->

<!-- only python -->
The signal of the record is a `Signal[T]`.
<!-- end only -->

<!-- only go -->
The signal of the record is a `nativane.Signal[T]`.
<!-- end only -->

<!-- only typescript -->
The signal of the record is a `Signal<T>`.
<!-- end only -->

<!-- only csharp -->
The signal of the record is a `Signal<T>`.
<!-- end only -->
