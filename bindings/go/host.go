package nativane

/*
#include "bridge.h"
*/
import "C"

// A Followable is a handle that [Follow] takes: a [NativeHost], or that of an extension.
type Followable interface {
	followed() (node, string)
}

func (n NativeHost) followed() (node, string) { return n.node, "NativeHost" }

// Follow has the widget in a [NativeHost] follow a state or a signal, and returns the
// host: show gets the value and shows it in the widget, whose properties Nativane does
// not know. Content of the package for the platform puts the widget in.
//
//	level := nativane.NewState(ui, 0.5)
//	nativane.Follow(gtk.Content(ui.NativeHost(), bar), level, func(level float64) {
//		C.gtk_level_bar_set_value(bar, C.double(level))
//	})
//
// It never runs inside this call: first after the function or handler that makes it, in
// the turn that shows the interface or the change. Then it runs after each handler that
// has changed the signal, once, with the value of that moment.
//
// The function may do whatever a handler may. Nothing but the signal is followed, so
// [Combine] several, or call this for each: a second call adds a function and replaces
// none.
//
// It ends with the node. Until then it also runs while the host is hidden, is in no
// window or has no widget. So who takes the widget out, or puts another one in, with GTK
// or on macOS keeps a reference to the one that the function uses.
//
// It is a function and not a method of [NativeHost], because a method in Go has no type
// parameters of its own before Go 1.27.
func Follow[T any, H Followable](host H, signal Signal[T], show func(value T)) H {
	const of, method = "nativane", "Follow"
	node, name := host.followed()
	if !node.isUsable(name, method) {
		return host
	}
	from := call{of, method, here()}
	follows := coreOf(signal)
	if follows == nil {
		node.app.complain(&from, nilSignal)
		return host
	}
	if show == nil {
		node.app.complain(&from, nilFunction)
		return host
	}
	// It holds the place with the value and not the signal, so that the signal can be
	// released.
	cell := follows.cell
	run := func() {
		if cell.isThere {
			show(cell.value)
		}
	}
	handle := newHandle(&callback{call: from, app: node.app, run: run})
	node.app.check(C.nativane_go_effect_new(node.id, follows.id, handle), of, method)
	return host
}

// A Rect is a place in the widget of a [NativeHost], in logical pixels from its corner at
// the top left.
type Rect struct {
	X, Y, Width, Height float64
}

// A Part is a place in the widget of a [NativeHost] that has a name, such as a bar of a
// chart.
type Part struct {
	// Name is the one by which it is clicked. No other part of the host has it.
	Name string
	// Text is what it shows or means, for people, such as "Jan: 40".
	Text string
	// Frame is where it is in the host.
	Frame Rect
}

// Parts has a function tell the parts of the widget in it, such as the bars of a chart,
// for an agent that looks at the application.
//
//	rating := nativane.NewState(ui, 3)
//	host.KindName("Rating").
//		BindValue(nativane.Map(rating, strconv.Itoa)).
//		OnSetValue(func(value string) {
//			if stars, err := strconv.Atoi(value); err == nil && stars >= 1 && stars <= 5 {
//				rating.Set(stars)
//			}
//		}).
//		Parts(func() []nativane.Part {
//			parts := make([]nativane.Part, 5)
//			for i := range parts {
//				parts[i].Name = strconv.Itoa(i + 1)
//				parts[i].Text = parts[i].Name + " stars"
//				parts[i].Frame = nativane.Rect{X: float64(i) * 28, Width: 28, Height: 26}
//			}
//			return parts
//		})
//
// It is asked whenever somebody looks, and only then, so it tells what is there now and
// nothing has to be said when that changes. It may read states but not set any. A second
// call replaces it.
func (n NativeHost) Parts(parts func() []Part) NativeHost {
	if c, isGiven := n.handler("NativeHost", "Parts", parts, parts == nil); isGiven {
		n.app.check(C.nativane_go_set_parts(n.id, newHandle(c)), "NativeHost", "Parts")
	}
	return n
}
