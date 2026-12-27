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

[The documentation of the package](nativane.go) says how it works, and the methods in [generated.go](generated.go) what each kind of node has; `go doc -all github.com/ventrion/nativane/bindings/go` shows both. [examples/form](examples/form/main.go) has text fields and checks what the user enters. The reasons for its shape are in [ADR 0015](../../docs/adr/0015-go-binding.md).

It needs Go 1.24 or later with cgo, so a C compiler, and the shared library of Nativane. It uses no other module. Nothing is published yet. From a checkout, with Rust and the development files of GTK 4.14 or later:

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

The package [gtk](gtk/gtk.go) shows widgets of GTK in a native host. It takes a pointer to a `GtkWidget`, so it works with any binding of GTK4 for Go, and with cgo.

`scripts/binding-tests.sh go gtk` runs the tests; AGENTS.md has the rest.
