# Nativane for Go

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

It needs Go 1.24 or later with cgo, so a C compiler, and the shared library of Nativane. It uses no other module. Nothing is published yet. From a checkout, on Linux with Rust and the development files of GTK 4.14 or later:

```sh
cargo build --release -p nativane-ffi
export CGO_LDFLAGS="-L$PWD/target/release -Wl,-rpath,$PWD/target/release"
cd bindings/go
go run ./examples/counter
```

`-L` is for the linker, and `-rpath` lets the program find the library when it runs. If the library is where the system looks, such as `/usr/lib`, neither is needed. A program for others has the library next to it, with `-Wl,-rpath,\$ORIGIN`, or in it: if the directory of `-L` has `libnativane_ffi.a` and not the shared library, that is linked, and `CGO_LDFLAGS` then also needs `$(pkg-config --libs gtk4)`.

Another module names the checkout until there is a version:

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

## Widgets of GTK

The package [gtk](gtk/gtk.go) shows widgets of GTK in a native host. It takes a pointer to a `GtkWidget`, so it works with any binding of GTK4 for Go, and with cgo.

`scripts/binding-tests.sh go gtk` runs the tests, and `go win32` in Git Bash those on Windows; AGENTS.md has the rest.
