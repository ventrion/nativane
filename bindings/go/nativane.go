// Package nativane makes native user interfaces, written in plain Go.
//
//	func main() {
//		err := nativane.NewApp("org.example.Counter").Run(func(ui nativane.UI) error {
//			count := nativane.NewState(ui, 0)
//			text := nativane.Map(count, func(n int) string { return fmt.Sprint("Count: ", n) })
//
//			ui.Window().Title("Counter").Child(
//				ui.Column().Padding(16).Gap(12).Children(
//					ui.Label().BindText(text),
//					ui.Button().Text("Increment").OnClick(func() {
//						count.Update(func(n int) int { return n + 1 })
//					}),
//				),
//			)
//			return nil
//		})
//		if err != nil {
//			log.Fatal(err)
//		}
//	}
//
// # How it works
//
// The [UI] makes the nodes. It has a method for each kind. [NewState] makes the
// values that change, and [NewRecords] the many items that a [Table] or a [List] shows.
//
// A node is a handle with a method for each property. label.Text("a") sets the
// text, whether the interface is being built or a handler runs an hour later. Each
// such method returns the handle, so that calls can be chained.
//
// A property takes a value, and a second method with Bind in front of its name
// takes a [Signal] that the property then follows: label.BindText(text). A value
// ends that. [Map] and [Combine] compute a signal from others.
//
// State goes one way. A text input or checkbox that follows a state needs a handler
// that sets it, or the user cannot change it:
//
//	ui.TextInput().BindValue(name).OnChange(name.Set)
//
// Handlers get what the event carries, and return nothing. A handler can be
// replaced but not added to; it lives as long as its node.
//
// # Errors
//
// No method of a node or state returns an error. [App.Run] returns all wrong calls
// that were made while the interface was built, each with file and line, and then
// shows nothing. Later ones go to the handler of [App.OnError], or to stderr, and
// the application goes on.
//
// So does a panic in a handler, in a posted function, and in a function given to
// [Map], [Combine] or [TableRecords]: it is recovered, and becomes an [Error] with its place and
// its stack. A panic in the function that builds the interface is not recovered.
// runtime.Goexit, which FailNow and Fatal of package testing call, cannot be stopped
// in a handler and ends the application. On the goroutine of main, it ends the
// program.
//
// # Goroutines
//
// Everything belongs to the goroutine that has called [App.Run], which should be
// that of main. Importing this package keeps the goroutine of main on the first
// thread of the process, which the platforms want, so a switch between it and
// another goroutine takes a little longer than usual.
//
// Only [UI.Post] and [UI.Quit] work on any goroutine. Everything else is an error
// there and does nothing: [State.Set] changes nothing, and [State.Get] returns the
// zero value. That error goes to stderr. See [UI.Post] for bringing in the result of
// another goroutine. A handler that waits, for a channel for example, stops the whole
// interface.
//
// Handlers may use the variables around them without a lock, as all of them run on
// the same goroutine, one after the other.
//
// # Ctrl-C
//
// Ctrl-C ends a Go program at once, without the handlers of [Window.OnClosed]. An
// application that has something to save there asks for the signal instead:
//
//	interrupts := make(chan os.Signal, 1)
//	signal.Notify(interrupts, os.Interrupt)
//	go func() {
//		<-interrupts
//		ui.Quit()
//	}()
//
// # Building
//
// It needs cgo with a C compiler, and the library of Nativane, libnativane_ffi, for
// the linker and when the program runs. If that is not where the system looks,
// CGO_LDFLAGS says where it is:
//
//	export CGO_LDFLAGS="-L/opt/nativane/lib -Wl,-rpath,/opt/nativane/lib"
//
// On Windows the library is nativane_ffi.dll and cgo needs a GCC, such as MinGW-w64.
// There is no -rpath: the library has to be next to the program or in PATH. On macOS it
// is libnativane_ffi.dylib, and cgo needs the command line tools of Xcode.
//
// Widgets of the platform are in packages of their own, gtk, win32 and appkit.
package nativane
