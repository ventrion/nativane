# Nativane for Go

**This is an alpha.** The API still changes, and a new version may break an application: name the exact version that you use.

```go
package main

import (
	"fmt"
	"log"

	nativane "github.com/ventrion/nativane/bindings/go"
)

func main() {
	err := nativane.NewApp("dev.nativane.Counter").Run(func(ui nativane.UI) error {
		count := nativane.NewState(ui, 0)
		text := nativane.Map(count, func(n int) string { return fmt.Sprint("Count: ", n) })

		ui.Window().ID("main").Title("Counter").Width(280).Child(
			ui.Column().Padding(16).Gap(12).Align(nativane.AlignStretch).Children(
				ui.Label().ID("count").BindText(text),
				ui.Row().Gap(8).Justify(nativane.JustifyEnd).Children(
					ui.Button().ID("reset").Text("Reset").OnClick(func() { count.Set(0) }),
					ui.Button().ID("increment").Text("Increment").OnClick(func() {
						count.Update(func(n int) int { return n + 1 })
					}),
				),
			),
		)
		return nil
	})
	if err != nil {
		log.Fatal(err)
	}
}
```

[The documentation of the package](nativane.go) says how it works, and the methods in [generated.go](generated.go) what each kind of node has; `go doc -all` in this directory shows both. [examples/form](examples/form/main.go) has text fields and checks what the user enters. The reasons for its shape are in [ADR 0015](../../docs/adr/0015-go-binding.md).

It needs Go 1.24 or later with cgo, so a C compiler, and the shared library of Nativane. It uses no other module. [The reference for Go](../../skills/nativane/reference/go.md#depend-on-it) says how to take both from a release. From a checkout, on Linux with Rust and the development files of GTK 4.14 or later:

```sh
cargo build --release -p nativane-ffi
export CGO_LDFLAGS="'-L$PWD/target/release' '-Wl,-rpath,$PWD/target/release'"
cd bindings/go
go run ./examples/counter
```

`-L` is for the linker, and `-rpath` lets the program find the library when it runs. **The quotes inside the value** keep a directory with a space together: Go splits the value at spaces. If the library is where the system looks, such as `/usr/lib`, neither is needed. A program for others has the library next to it, with `-Wl,-rpath,\$ORIGIN`, or in it: if the directory of `-L` has `libnativane_ffi.a` and not the shared library, that is linked, and `CGO_LDFLAGS` then also needs `$(pkg-config --libs gtk4)`.

Another module can name the checkout in place of a version:

```sh
go mod edit -require github.com/ventrion/nativane/bindings/go@v0.0.0 \
    -replace github.com/ventrion/nativane/bindings/go=/path/to/nativane/bindings/go
```

## On Windows

cgo needs a GCC for Windows on the `PATH`, such as [MinGW-w64](https://www.mingw-w64.org/downloads/), and not Visual Studio. Only who builds the library needs that, for Rust; it has a plain C interface, so it does not matter that another compiler has made it. In PowerShell:

```powershell
cargo build --release -p nativane-ffi
mkdir lib
copy target\release\nativane_ffi.dll lib
$env:CGO_LDFLAGS = "`"-L$PWD\lib`""
$env:PATH = "$PWD\lib;$env:PATH"
cd bindings\go
go run .\examples\counter
```

- **Quotes inside the value** of `CGO_LDFLAGS` keep a directory with a space, such as `C:\Users\First Last`, together: Go splits the value at spaces.
- **A directory for the library alone:** the linker needs only the file `nativane_ffi.dll`. In `target\release` it would take `nativane_ffi.lib` first, the static library, which is for Visual Studio.
- **When the program runs,** Windows looks for the library next to it, and then in the directories of `PATH`. For a program that you give to others, put it next to that. It needs the runtime of Visual C++ (`vcruntime140.dll`), which most computers have and the "Visual C++ Redistributable" brings.
- **Without a console window:** `go build -ldflags -H=windowsgui`. What is printed is lost then, so give `App.OnError` a handler and show the error of `Run`.

The package [win32](win32/win32.go) shows windows of Win32 in a native host, given by their `HWND`, and makes the controls of Windows for it.

## On macOS

It needs the command line tools of Xcode (`xcode-select --install`), and the commands are the same as on Linux. The library is `libnativane_ffi.dylib`.

- **The goroutine of main** is the only one that may have windows, as macOS wants the first thread of the process for them. The package keeps main on it, so call `Run` from `main` and nothing else is to be done. On another goroutine it returns an error.
- **Tests** run on goroutines of their own. One that runs an application needs a `TestMain` that runs the tests in a goroutine and does on its own what they send it, as in [appkit_test.go](appkit/appkit_test.go).
- **The linker warns** of a duplicate `-rpath` and library, which it ignores.
- **A program for others** has the library next to it, with `-Wl,-rpath,@executable_path`, or in it: if the directory of `-L` has `libnativane_ffi.a` alone, `CGO_LDFLAGS` also needs `-framework AppKit -framework Foundation -framework CoreFoundation -lobjc -liconv`.
- **In the Dock and the menu bar** it has the name of its file. Command and Q asks every window to close, as the user does with its button. `NATIVANE_BACKGROUND=1` keeps the windows behind those of others and gives the application a clipboard of its own, so that it neither reads nor changes that of the user, for tests.

The package [appkit](appkit/appkit.go) shows views of AppKit in a native host, given by the address of the `NSView`. cgo compiles Objective-C itself, with `#cgo CFLAGS: -x objective-c`; [reference.go](internal/appkittest/reference.go) is an example.

## Widgets of GTK

The package [gtk](gtk/gtk.go) shows widgets of GTK in a native host. It takes a pointer to a `GtkWidget`, so it works with any binding of GTK4 for Go, and with cgo.

`scripts/binding-tests.sh go gtk` runs the tests, `go win32` in Git Bash those on Windows, and `go appkit` those on macOS; AGENTS.md has the rest.
