package main

import (
	"fmt"
	"strings"

	nativane "github.com/ventrion/nativane/bindings/go"
)

// eventLog is what the handlers have been told, for the suite to see: the text of
// a label that is not visible.
type eventLog struct {
	ui    nativane.UI
	lines *nativane.State[string]
}

func newEventLog(ui nativane.UI) eventLog {
	return eventLog{ui, nativane.NewState(ui, "")}
}

// label has to be somewhere in a window.
func (l eventLog) label() nativane.Label {
	return l.ui.Label().ID("log").Visible(false).BindText(l.lines)
}

// event says that the handler of an event at the node with this id runs.
func (l eventLog) event(id, event string) {
	l.write(id + "." + event)
}

// eventWith does the same for an event that carries a value.
func (l eventLog) eventWith(id, event string, value any) {
	if list, isList := value.([]string); isList {
		value = strings.Join(list, " ")
	}
	l.write(fmt.Sprintf("%s.%s: %v", id, event, value))
}

func (l eventLog) write(line string) {
	l.lines.Update(func(all string) string { return all + line + "\n" })
}
