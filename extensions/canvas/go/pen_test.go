//go:build standin

// The rules of the pen in Go, as section 11 of the architecture document has them, with
// the library in tests/stand_in.c, which has to be the libnativane_canvas that is linked.
package canvas_test

import (
	"fmt"
	"math"
	"os"
	"path/filepath"
	"runtime"
	"slices"
	"strconv"
	"strings"
	"testing"

	nativane "github.com/ventrion/nativane/bindings/go"
	canvas "github.com/ventrion/nativane/extensions/canvas/go"
	"github.com/ventrion/nativane/extensions/canvas/go/internal/standin"
)

// GTK takes one thread for all applications of a process, and that of main is free.
var toMain = make(chan func())

func TestMain(m *testing.M) {
	go func() {
		code := m.Run()
		toMain <- func() { os.Exit(code) }
	}()
	for function := range toMain {
		function()
	}
}

// run runs an application, whose steps each have a turn of their own, and returns its
// errors as "line Type.Method: message", all in this file.
func run(t *testing.T, build func(ui nativane.UI) []func()) (told []string) {
	t.Helper()
	done := make(chan any)
	toMain <- func() {
		defer func() { done <- recover() }()
		standin.View(300, 150, 0, false)
		standin.Drawn()
		standin.Tried()
		standin.Animated()
		app := nativane.NewApp("org.example.Test")
		app.OnError(func(err *nativane.Error) {
			if filepath.Base(err.File) != "pen_test.go" {
				t.Errorf("the error is not of this file: %v", err)
			}
			told = append(told, fmt.Sprintf("%d %s.%s: %s", err.Line, err.Type, err.Method,
				err.Message))
		})
		if err := app.Run(func(ui nativane.UI) error {
			// What the first turn has shown is there for the first step.
			steps := append([]func(){func() {}}, build(ui)...)
			var next func()
			next = func() {
				if len(steps) == 0 {
					ui.Quit()
					return
				}
				step := steps[0]
				steps = steps[1:]
				step()
				// After what the step has caused.
				ui.Post(next)
			}
			ui.Post(next)
			return nil
		}); err != nil {
			t.Error(err)
		}
	}
	if value := <-done; value != nil {
		panic(value)
	}
	return told
}

// line is that of the call.
func line() int {
	_, _, line, _ := runtime.Caller(1)
	return line
}

func equal[T any](t *testing.T, found, expected T) {
	t.Helper()
	if fmt.Sprintf("%#v", found) != fmt.Sprintf("%#v", expected) {
		t.Errorf("\n   found: %#v\nexpected: %#v", found, expected)
	}
}

// was says how often it was drawn and tried since the last question.
func was(t *testing.T, drawn, tried int) {
	t.Helper()
	equal(t, [2]int{standin.Drawn(), standin.Tried()}, [2]int{drawn, tried})
}

func TestItDrawsWhenSomethingHasChangedAndNotElse(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		value, other := nativane.NewState(ui, 1.0), nativane.NewState(ui, 1.0)
		chosen := nativane.NewState(ui, "a")
		node := canvas.New(ui, value, func(pen *canvas.Pen, now float64) {
			x := 0.0
			if pen.Part("a", "", canvas.Rect{}) {
				x = 1
			}
			pen.Fill(canvas.Text).Circle(x, pen.Width(), now)
		})
		ui.Window().Child(node.BindValue(chosen).OnChange(chosen.Set))
		shown := func() []float64 {
			all := standin.Numbers()
			return all[len(all)-3:]
		}
		return []func(){func() {
			equal(t, shown(), []float64{1, 300, 1})
			// The value, and then the chosen part, which is a signal too.
			was(t, 2, 0)
			value.Set(1)
			other.Set(2)
			chosen.Set("a")
			standin.Frame(false)
		}, func() {
			was(t, 0, 0)
			value.Set(5)
			value.Set(2)
		}, func() {
			was(t, 1, 0)
			equal(t, shown()[2], 2)
			// The size is another one, and it is drawn before the picture comes.
			standin.View(200, 100, 0, false)
			standin.Frame(true)
			was(t, 1, 0)
			equal(t, shown()[1], 200)
			// The user chooses, which is seen before the application knows.
			standin.Choose("b")
			equal(t, shown()[0], 0)
			equal(t, chosen.Get(), "a")
		}, func() {
			was(t, 1, 0)
			equal(t, chosen.Get(), "b")
			chosen.Set("a")
		}, func() {
			was(t, 1, 0)
			equal(t, shown()[0], 1)
			node.Destroy()
			value.Set(3)
		}, func() { was(t, 0, 0) }}
	})
	equal(t, told, nil)
}

func TestADrawingHasEveryShapeWithItsPaint(t *testing.T) {
	var kept *canvas.Pen
	var brush canvas.Brush
	told := run(t, func(ui nativane.UI) []func() {
		value := nativane.NewState(ui, 0)
		node := canvas.New(ui, value, func(pen *canvas.Pen, now int) {
			if now != 0 {
				// What was kept of the drawing before does nothing in this one.
				kept.Fill(canvas.Text).Circle(1, 1, 1)
				brush.Circle(1, 1, 1)
				brush.Circle(math.NaN(), 1, 1)
				return
			}
			pen.Fill(canvas.Accent).Rect(canvas.Rect{X: 1, Y: 2, Width: 3, Height: 4})
			pen.Stroke(canvas.Own(0x1c71d8, 0xffffff).Opacity(0.5), 2).
				RoundRect(canvas.Rect{X: 1, Y: 2, Width: 3, Height: 4}, 5)
			pen.Stroke(canvas.Muted, -1).Polyline([]canvas.Point{{X: 1, Y: 2}, {X: 3, Y: 4}})
			pen.Fill(canvas.Background).Polygon([]canvas.Point{{X: 1, Y: 2}})
			pen.Fill(canvas.Separator).Text(1, 2, "ä")
			pen.TextSize(20)
			equal(t, pen.Measure("two"), canvas.Size{Width: 60, Height: 20})
			// The size of the pen within the call of a shape.
			pen.Fill(canvas.Text).Text(pen.Width()-10, pen.Height(), "b")
			pen.Part("name", "words", canvas.Rect{X: 1, Y: 2, Width: 3, Height: 4})
			// What comes of itself in a small window shows nothing.
			pen.Fill(canvas.Text.Opacity(7)).RoundRect(canvas.Rect{Width: -8, Height: -1}, -1)
			pen.Fill(canvas.Text).Circle(16777216, 0, -1)
			// Of any size, as it is no place.
			equal(t, pen.Glide("sold", 1e300, 0.2), 1e300)
			kept, brush = pen, pen.Fill(canvas.Text)
		})
		ui.Window().Child(node)
		return []func(){func() {
			const blue, white = 0x1c71d8ff, 0xffffffff
			equal(t, standin.Numbers(), []float64{
				1, -1, -1, 1, -1, 1, 2, 3, 4,
				2, blue, white, 0.5, 2, 1, 2, 3, 4, 5,
				4, -3, -3, 1, 0, 2, 1, 2, 3, 4,
				5, -4, -4, 1, -1, 1, 1, 2,
				6, -5, -5, 1, -1, 1, 2, 0, 2,
				6, -2, -2, 1, -1, 290, 150, 20, 1,
				7, 4, 5, 1, 2, 3, 4,
				2, -2, -2, 7, -1, 0, 0, -8, -1, -1,
				3, -2, -2, 1, -1, 16777216, 0, -1,
			})
			equal(t, standin.TextOf(), "äbnamewords")
			// After the call of draw the pen does nothing and says nothing.
			kept.TextSize(-1)
			equal(t, kept.Measure("a"), canvas.Size{})
			equal(t, kept.Part("a", "", canvas.Rect{X: math.NaN()}), false)
			equal(t, kept.Glide("a", math.NaN(), 1) != 0, true)
			kept.Fill(canvas.Text).Circle(math.NaN(), 0, 0)
			brush.Rect(canvas.Rect{X: math.NaN()})
			canvas.Brush{}.Text(0, 0, "a")
			value.Set(1)
		}, func() {
			equal(t, len(standin.Numbers()), 0)
		}}
	})
	equal(t, told, nil)
}

// refuses is what an error says of a drawing that is wrong unless the state is 0. The one
// before stays.
func refuses(t *testing.T, at int, message string, draw func(pen *canvas.Pen)) {
	t.Helper()
	told := run(t, func(ui nativane.UI) []func() {
		value := nativane.NewState(ui, 0)
		ui.Window().Child(canvas.New(ui, value, func(pen *canvas.Pen, now int) {
			if now == 0 {
				pen.Part("before", "", canvas.Rect{})
				return
			}
			pen.Part("after", "", canvas.Rect{})
			draw(pen)
		}))
		return []func(){func() {
			standin.Drawn()
			standin.Tried()
			value.Set(1)
		}, func() {
			was(t, 0, 1)
			equal(t, standin.TextOf(), "before")
			// It is not tried again without a reason, but with one.
			standin.Frame(false)
			was(t, 0, 0)
			standin.Frame(true)
			was(t, 0, 1)
		}, func() { value.Set(0) }, func() {
			was(t, 1, 0)
			equal(t, standin.Animated(), 0)
		}}
	})
	expected := fmt.Sprintf("%d %s", at, message)
	equal(t, told, []string{expected, expected})
}

func TestAnErrorInADrawingNamesTheLineAndTheDrawingBeforeStays(t *testing.T) {
	nan, inf := math.NaN(), math.Inf(1)
	refuses(t, line()+1, "Pen.Circle: NaN is no number to draw with", func(pen *canvas.Pen) {
		pen.Fill(canvas.Text).Circle(1, nan, 1)
	})
	// The first of them alone, as others often follow from it.
	refuses(t, line()+1, "Pen.Glide: inf is no number to draw with", func(pen *canvas.Pen) {
		high := pen.Glide("high", inf, 1)
		pen.Fill(canvas.Text).Rect(canvas.Rect{Width: 1, Height: high})
	})
	refuses(t, line()+2, `Pen.Glide: the name "high" has two values in this drawing`, func(pen *canvas.Pen) {
		pen.Glide("high", 1, 0.2)
		pen.Glide("high", 2, 0.2)
	})
	refuses(t, line()+1, "Pen.Text: 0xff0000ff is no colour of the form 0xRRGGBB", func(pen *canvas.Pen) {
		pen.Stroke(canvas.Own(0xff, 0xff0000ff), 1).Text(0, 0, "")
	})
	refuses(t, line()+1, "Pen.TextSize: a font cannot have the size -1.5", func(pen *canvas.Pen) {
		pen.TextSize(-1.5)
	})
	refuses(t, line()+1, "Pen.TextSize: a font cannot have the size 8193: it is at most 8192", func(pen *canvas.Pen) {
		pen.TextSize(8193)
	})
	const most = " is too large to draw with: a place or a size is at most 16777216"
	refuses(t, line()+1, "Pen.Part: -16777218"+most, func(pen *canvas.Pen) {
		pen.Part("a", "", canvas.Rect{X: -16777218, Width: 1, Height: 1})
	})
	refuses(t, line()+1, "Pen.Polyline: 100000000"+most, func(pen *canvas.Pen) {
		pen.Stroke(canvas.Text, 1e8).Polyline(nil)
	})
	refuses(t, line()+1, "Pen.Polygon: -inf is no number to draw with", func(pen *canvas.Pen) {
		pen.Fill(canvas.Text).Polygon([]canvas.Point{{X: -inf}})
	})
	refuses(t, line()+1, "Pen.RoundRect: NaN is no number to draw with", func(pen *canvas.Pen) {
		pen.Fill(canvas.Text).RoundRect(canvas.Rect{}, nan)
	})
	refuses(t, line()+1, "Pen.Rect: inf is no number to draw with", func(pen *canvas.Pen) {
		pen.Fill(canvas.Text.Opacity(inf)).Rect(canvas.Rect{})
	})
	refuses(t, line()+1, `Pen.Measure: the text is not UTF-8: "\xff"`, func(pen *canvas.Pen) {
		pen.Measure("\xff")
	})
	refuses(t, line()+1, `Pen.Text: the text is not UTF-8: "\xff"`, func(pen *canvas.Pen) {
		pen.Fill(canvas.Text).Text(0, 0, "\xff")
	})
}

func TestAValueGlidesAsInEveryLanguage(t *testing.T) {
	file, err := os.ReadFile("../tests/glide.txt")
	if err != nil {
		t.Fatal(err)
	}
	var steps [][6]float64
	for _, one := range strings.Split(strings.TrimSpace(string(file)), "\n") {
		if strings.HasPrefix(one, "#") {
			continue
		}
		var step [6]float64
		for i, field := range strings.Fields(one) {
			if step[i], err = strconv.ParseFloat(field, 64); err != nil {
				t.Fatal(err)
			}
		}
		steps = append(steps, step)
	}
	if len(steps) <= 20 {
		t.Fatal("too few steps")
	}
	var shown []float64
	told := run(t, func(ui nativane.UI) []func() {
		at := 0
		ui.Window().Child(canvas.New(ui, nativane.NewState(ui, 0), func(pen *canvas.Pen, _ int) {
			step := steps[at]
			at++
			pen.Part("a", "", canvas.Rect{})
			pen.Fill(canvas.Text).Circle(0, 0, 0)
			shown = append(shown, pen.Glide("a", step[1], step[2]))
		}))
		standin.View(300, 150, steps[0][0], true)
		return []func(){func() {
			equal(t, standin.Drawn(), 1)
			equal(t, standin.Animated(), 0)
			for i, step := range steps[1:] {
				standin.View(300, 150, step[0], step[3] != 0)
				// The pen draws by itself while something is on its way.
				standin.Frame(steps[i][5] == 0)
				equal(t, standin.Drawn(), 1)
				equal(t, standin.Animated(), int(step[5]))
			}
		}}
	})
	expected := make([]float64, len(steps))
	for i, step := range steps {
		expected[i] = step[4]
	}
	equal(t, slices.Equal(shown, expected), true)
	equal(t, told, nil)
}

func TestBeforeThePlatformHasLaidItOutItHasTheSizeThatNativaneComputed(t *testing.T) {
	told := run(t, func(ui nativane.UI) []func() {
		standin.View(0, 0, 0, false)
		node := canvas.New(ui, nativane.NewState(ui, 0), func(pen *canvas.Pen, _ int) {
			pen.Fill(canvas.Text).Circle(pen.Width(), pen.Height(), 0)
		})
		ui.Window().Child(ui.Column().Child(node))
		return []func(){func() {
			// Without a size there is nothing to draw on.
			was(t, 0, 0)
			node.Width(80).Height(20)
		}, func() {
			standin.Frame(true)
			was(t, 1, 0)
			equal(t, standin.Numbers()[5:7], []float64{80, 20})
		}}
	})
	equal(t, told, nil)
}

func TestADrawingOnlyDraws(t *testing.T) {
	var made, set int
	told := run(t, func(ui nativane.UI) []func() {
		value, second := nativane.NewState(ui, 0), nativane.NewState(ui, 1)
		made = line() + 1
		node := canvas.New(ui, value, func(pen *canvas.Pen, now int) {
			pen.Part("a", "", canvas.Rect{})
			if now == 0 {
				return
			}
			second.Get()
			set = line() + 1
			second.Set(5)
		})
		ui.Window().Child(node)
		return []func(){func() { value.Set(1) }, func() {
			equal(t, second.Get(), 1)
			value.Set(2)
		}}
	})
	refused := fmt.Sprintf("%d State.Set: nothing can be changed while a signal, a text of a "+
		"row or an order is computed", set)
	equal(t, len(told), 3)
	if len(told) == 3 {
		equal(t, strings.HasPrefix(told[0], fmt.Sprintf("%d Canvas.Draw: ", made)), true)
		equal(t, strings.Contains(told[0], "is no input"), true)
		equal(t, told[1:], []string{refused, refused})
	}
}

func TestADrawingThatDestroysItsCanvasIsAnErrorAtTheLineThatHasMadeIt(t *testing.T) {
	// Once in a turn, and once within the library.
	for _, isWithin := range []bool{false, true} {
		var made, drawings int
		told := run(t, func(ui nativane.UI) []func() {
			value, around := nativane.NewState(ui, 0), ui.Column()
			made = line() + 1
			around.Child(canvas.New(ui, value, func(pen *canvas.Pen, _ int) {
				if drawings++; drawings == 1 {
					return
				}
				around.Destroy()
				// What the pen does after it is no other error.
				equal(t, pen.Part("a", "", canvas.Rect{}), false)
				equal(t, pen.Measure("a"), canvas.Size{})
				equal(t, pen.Width(), 300)
				pen.Fill(canvas.Text).Circle(0, 0, 1)
			}))
			ui.Window().Child(ui.Column().Child(around))
			return []func(){func() {
				if isWithin {
					standin.Frame(true)
					equal(t, drawings, 2)
				} else {
					value.Set(1)
				}
			}, func() { value.Set(2) }}
		})
		equal(t, drawings, 2)
		equal(t, told, []string{
			fmt.Sprintf("%d Canvas.Draw: the drawing has destroyed its canvas", made)})
	}
}

// Only one error is told: that the canvas is destroyed only if the drawing has ended
// without another.
func TestADrawingThatDestroysItsCanvasAndThenFailsTellsOneError(t *testing.T) {
	for _, one := range []struct {
		isWrong  bool
		expected string
	}{{false, "Canvas.Draw: panic: no (at "}, {true, "Pen.TextSize: a font cannot have the size -1"}} {
		var at int
		told := run(t, func(ui nativane.UI) []func() {
			value, around := nativane.NewState(ui, 0), ui.Column()
			made := line() + 1
			around.Child(canvas.New(ui, value, func(pen *canvas.Pen, now int) {
				if now == 0 {
					return
				}
				if one.isWrong {
					at = line() + 1
					pen.TextSize(-1)
				}
				around.Destroy()
				panic("no")
			}))
			if !one.isWrong {
				at = made
			}
			ui.Window().Child(ui.Column().Child(around))
			return []func(){func() { value.Set(1) }, func() {}}
		})
		equal(t, len(told), 1)
		if len(told) > 0 {
			equal(t, strings.HasPrefix(told[0], fmt.Sprintf("%d %s", at, one.expected)), true)
		}
	}
}

// One call of the table below.
type step int

const (
	wrongCall step = iota
	otherWrongCall
	end
	panics
)

// The same table as in the tests of the other languages.
func TestADrawingTellsTheFirstErrorOnly(t *testing.T) {
	const (
		toldWrong = "Pen.TextSize: a font cannot have the size -1"
		toldEnd   = "Canvas.Draw: the drawing has destroyed its canvas"
		toldPanic = "Canvas.Draw: panic: no (at "
	)
	for _, one := range []struct {
		steps []step
		told  string
	}{
		{[]step{wrongCall}, toldWrong},
		{[]step{wrongCall, otherWrongCall}, toldWrong},
		{[]step{wrongCall, end}, toldWrong},
		{[]step{end, wrongCall}, toldWrong},
		{[]step{wrongCall, panics}, toldWrong},
		{[]step{wrongCall, end, panics}, toldWrong},
		{[]step{end, wrongCall, panics}, toldWrong},
		{[]step{end}, toldEnd},
		{[]step{end, panics}, toldPanic},
		{[]step{panics}, toldPanic},
	} {
		var made, at, drawn int
		told := run(t, func(ui nativane.UI) []func() {
			value, around := nativane.NewState(ui, 0), ui.Column()
			made = line() + 1
			around.Child(canvas.New(ui, value, func(pen *canvas.Pen, now int) {
				if now != 1 {
					return
				}
				for _, next := range one.steps {
					switch next {
					case wrongCall:
						at = line() + 1
						pen.TextSize(-1)
					case otherWrongCall:
						pen.Fill(canvas.Text).Circle(0, 0, math.NaN())
					case end:
						around.Destroy()
					case panics:
						panic("no")
					}
				}
			}))
			// One that draws well whatever became of the other one.
			good := canvas.New(ui, value, func(pen *canvas.Pen, now int) {
				pen.Fill(canvas.Text).Circle(float64(now), 0, 1)
			})
			ui.Window().Child(ui.Column().Child(around).Child(good))
			return []func(){
				func() { standin.Drawn(); value.Set(1) },
				func() { standin.Drawn(); value.Set(2) },
				func() { drawn = standin.Drawn() },
			}
		})
		// The second canvas, and the first one if it is still there.
		expected := 2
		if slices.Contains(one.steps, end) {
			expected = 1
		}
		equal(t, drawn, expected)
		line := made
		if one.told == toldWrong {
			line = at
		}
		equal(t, len(told), 1)
		if len(told) > 0 && !strings.HasPrefix(told[0], fmt.Sprintf("%d %s", line, one.told)) {
			t.Errorf("%v tells %q, not %q", one.steps, told[0], fmt.Sprintf("%d %s", line, one.told))
		}
	}
}

func TestAColorThatIsNoneIsAnError(t *testing.T) {
	refuses(t, line()+3, "Pen.Circle: a Color that nobody has made is no colour: take one "+
		"such as Accent, or one of Own", func(pen *canvas.Pen) {
		var none canvas.Color
		pen.Fill(none.Opacity(0.5)).Circle(1, 1, 1)
	})
}

func TestAPanicIsAnErrorOfTheDrawing(t *testing.T) {
	var made int
	told := run(t, func(ui nativane.UI) []func() {
		value := nativane.NewState(ui, 0)
		made = line() + 1
		ui.Window().Child(canvas.New(ui, value, func(pen *canvas.Pen, now int) {
			pen.Part("a", "", canvas.Rect{})
			pen.Glide("a", float64(now), 1)
			if now == 1 {
				panic("no")
			}
		}))
		standin.View(300, 150, 0, true)
		return []func(){func() {
			standin.Drawn()
			standin.Tried()
			value.Set(1)
		}, func() {
			was(t, 0, 1)
			standin.Frame(false)
			was(t, 0, 0)
			value.Set(2)
		}, func() { was(t, 1, 0) }}
	})
	equal(t, len(told), 1)
	if len(told) == 1 {
		equal(t, strings.HasPrefix(told[0], fmt.Sprintf("%d Canvas.Draw: panic: no (at ", made)), true)
	}
}

func TestAWrongCallOfThePenBeforeAPanicIsTheOneThatIsTold(t *testing.T) {
	refuses(t, line()+1, "Pen.TextSize: a font cannot have the size -1", func(pen *canvas.Pen) {
		pen.TextSize(-1)
		panic("no")
	})
}

func TestACanvasWithoutAFunctionOrASignalIsAnError(t *testing.T) {
	var at int
	told := run(t, func(ui nativane.UI) []func() {
		column := ui.Column()
		ui.Window().Child(column)
		return []func(){func() {
			at = line() + 1
			one := canvas.New[int](ui, nativane.NewState(ui, 0), nil)
			two := canvas.New(ui, nil, func(*canvas.Pen, int) {})
			column.Children(one, two)
		}}
	})
	equal(t, told, []string{
		fmt.Sprintf("%d Canvas.Draw: the function is nil", at),
		fmt.Sprintf("%d Canvas.Draw: the signal is nil", at+1),
	})
}
