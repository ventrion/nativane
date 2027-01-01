package canvas

// What an application draws with, written by hand on what is generated.

import (
	"fmt"
	"math"
	"strconv"
	"unicode/utf8"

	nativane "github.com/ventrion/nativane/bindings/go"
)

// The largest place and size, on each side of 0, and the largest font, as the library has
// them.
const (
	mostPlace = 16777216
	mostFont  = 8192
)

// A Rect is a place in a canvas, in logical pixels from its upper left corner.
type Rect = nativane.Rect

// A Point is one of a line or a polygon.
type Point struct{ X, Y float64 }

// A Size is that of a text, in logical pixels.
type Size struct{ Width, Height float64 }

// A Color is a colour by its role, which follows the look of the platform, light or
// dark, without another drawing, such as [Accent], or one of your own from [Own]. The
// zero value is no colour, and to draw with it is an error.
type Color struct {
	// Below 0, or 0 for one of the application.
	role        float64
	light, dark uint32
	// Whether Own has made it.
	isOwn bool
	// How much of what is below it covers, less than all.
	through float64
	isSeen  bool
}

var (
	// Accent is what is chosen or stands out.
	Accent = Color{role: -1}
	// Text is the colour of a text.
	Text = Color{role: -2}
	// Muted is what steps back: a remark, or a bar that is not chosen.
	Muted = Color{role: -3}
	// Background is what is behind the canvas.
	Background = Color{role: -4}
	// Separator is that of a thin line between things.
	Separator = Color{role: -5}
)

// Own is a colour of your own, for a light and for a dark look, each as 0xRRGGBB.
func Own(light, dark uint32) Color { return Color{light: light, dark: dark, isOwn: true} }

// Opacity is the colour, through which something is seen: 0 is nothing and 1 the whole
// colour.
func (c Color) Opacity(opacity float64) Color {
	c.through, c.isSeen = opacity, true
	return c
}

func (c Color) opacity() float64 {
	if c.isSeen {
		return c.through
	}
	return 1
}

// codes are the numbers of the drawing, or why it is no colour.
func (c Color) codes() ([2]float64, string) {
	if c.role < 0 {
		return [2]float64{c.role, c.role}, ""
	}
	if !c.isOwn {
		return [2]float64{}, "a Color that nobody has made is no colour: take one such as " +
			"Accent, or one of Own"
	}
	for _, one := range [2]uint32{c.light, c.dark} {
		if one > 0xFFFFFF {
			return [2]float64{}, fmt.Sprintf("%#x is no colour of the form 0xRRGGBB", one)
		}
	}
	return [2]float64{float64(c.light)*256 + 255, float64(c.dark)*256 + 255}, ""
}

// numberText is a number in an error.
func numberText(number float64) string {
	switch {
	case math.IsInf(number, 1):
		return "inf"
	case math.IsInf(number, -1):
		return "-inf"
	}
	return strconv.FormatFloat(number, 'f', -1, 64)
}

// Each of these says why one cannot draw with it, or nothing.

func wrongNumber(number float64) string {
	if math.IsNaN(number) || math.IsInf(number, 0) {
		return numberText(number) + " is no number to draw with"
	}
	return ""
}

func wrongPlaces(numbers ...float64) string {
	for _, number := range numbers {
		if why := wrongNumber(number); why != "" {
			return why
		}
		if math.Abs(number) > mostPlace {
			return fmt.Sprintf("%s is too large to draw with: a place or a size is at most %d",
				numberText(number), mostPlace)
		}
	}
	return ""
}

func wrongFont(size float64) string {
	if why := wrongNumber(size); why != "" {
		return why
	}
	switch {
	case size < 0:
		return "a font cannot have the size " + numberText(size)
	case size > mostFont:
		return fmt.Sprintf("a font cannot have the size %s: it is at most %d", numberText(size),
			mostFont)
	}
	return ""
}

func wrongText(text string) string {
	if utf8.ValidString(text) {
		return ""
	}
	return fmt.Sprintf("the text is not UTF-8: %q", text)
}

// A Pen draws on a canvas, each shape on top of those before it. All places and sizes
// are in logical pixels, from the upper left corner of the canvas. What lies beyond its
// edge is not seen.
//
// A number that is infinite or none is an error, which names the line, and the drawing
// before stays. So it is with a place or a size of more than 16777216 on either side of
// 0, a font of more than 8192, and a text that is not UTF-8.
//
// It is only for the call of draw that gets it, and only for the goroutine of that
// call: neither it nor a [Brush] of it may be used by another one. After the call it does
// nothing: [Pen.Measure] is 0, [Pen.Part] is false and [Pen.Glide] is the value that it
// is given.
type Pen struct {
	node   Canvas
	glides *glides
	// Whether draw has it.
	isOpen                  bool
	width, height, textSize float64
	drawing                 canvasDrawing
	// The first call that was wrong.
	wrong *mistake
}

type mistake struct {
	at  nativane.ExtensionPlace
	why string
}

// refuse keeps why a call cannot be done. The first one counts.
func (p *Pen) refuse(method, why string) {
	if p.wrong == nil {
		p.wrong = &mistake{nativane.ExtensionHere("Pen", method), why}
	}
}

// isThere says whether the drawing has not destroyed its canvas.
func (p *Pen) isThere() bool {
	_, _, isThere := nativane.ExtensionSize(p.node)
	return isThere
}

// Width is that of the canvas.
func (p *Pen) Width() float64 { return p.width }

// Height is that of the canvas.
func (p *Pen) Height() float64 { return p.height }

// Fill fills the next shape: pen.Fill(canvas.Accent).Rect(bar).
func (p *Pen) Fill(color Color) Brush { return Brush{p, color, -1} }

// Stroke draws the outline of the next shape, with a line of this width. Half of it is
// on each side of the edge.
func (p *Pen) Stroke(color Color, width float64) Brush {
	// Below 0 is what fills. A line that is less than nothing wide is none.
	if width < 0 {
		width = 0
	}
	return Brush{p, color, width}
}

// TextSize is the size of the font of the texts that follow. At first it is that of a
// Label, to which 0 returns.
func (p *Pen) TextSize(size float64) {
	if !p.isOpen {
		return
	}
	if why := wrongFont(size); why != "" {
		p.refuse("TextSize", why)
		return
	}
	p.textSize = size
}

// Measure is the size that this text has.
func (p *Pen) Measure(text string) Size {
	if !p.isOpen {
		return Size{}
	}
	if why := wrongText(text); why != "" {
		p.refuse("Measure", why)
		return Size{}
	}
	if !p.isThere() {
		return Size{}
	}
	width, height := p.node.measure(text, p.textSize)
	return Size{width, height}
}

// Part makes a place in the drawing a part that the user can choose, with a click, the
// arrow keys or a screen reader, as an option of a RadioGroup. The name is the value of
// the canvas then, and text is what people hear of the part.
//
// It returns whether it is the chosen one. It shows nothing by itself, but the ring of
// the focus.
func (p *Pen) Part(name, text string, frame Rect) bool {
	if !p.isOpen {
		return false
	}
	numbers := [4]float64{frame.X, frame.Y, frame.Width, frame.Height}
	why := wrongPlaces(numbers[:]...)
	if why == "" {
		why = wrongText(name)
	}
	if why == "" {
		why = wrongText(text)
	}
	if why != "" {
		p.refuse("Part", why)
		return false
	}
	p.drawing.Part(name, text, numbers)
	return p.isThere() && p.node.isChosen(name)
}

// Glide is value, or a number on the way there: when a value of this name is another one
// than in the drawing before, it goes there evenly within so many seconds. It ends at
// the value exactly.
//
// The first value of a name is there at once, and so is each while nobody can see the
// canvas or the user has switched animations off.
func (p *Pen) Glide(name string, value, seconds float64) float64 {
	if !p.isOpen {
		return value
	}
	why := wrongNumber(value)
	if why == "" {
		why = wrongNumber(seconds)
	}
	if why == "" {
		why = wrongText(name)
	}
	if why != "" {
		p.refuse("Glide", why)
		return value
	}
	now, isOne := p.glides.glide(name, value, seconds)
	if !isOne {
		p.refuse("Glide", fmt.Sprintf("the name %q has two values in this drawing", name))
		return value
	}
	return now
}

// A Brush draws shapes with one paint. [Pen.Fill] and [Pen.Stroke] make it.
//
// A shape that is less than nothing wide or high shows nothing, as it comes of itself in
// a small window.
type Brush struct {
	pen   *Pen
	color Color
	// The width of the line, or below 0 to fill.
	line float64
}

// codes are those of the colour for one more shape, unless something is wrong with it,
// and why says what already.
func (b Brush) codes(method, why string, numbers ...float64) ([2]float64, bool) {
	if b.pen == nil || !b.pen.isOpen {
		return [2]float64{}, false
	}
	if why == "" {
		why = wrongPlaces(numbers...)
	}
	if why == "" {
		why = wrongNumber(b.color.opacity())
	}
	if why == "" {
		why = wrongPlaces(b.line)
	}
	var codes [2]float64
	if why == "" {
		codes, why = b.color.codes()
	}
	if why != "" {
		b.pen.refuse(method, why)
		return codes, false
	}
	return codes, true
}

// Rect is a rectangle.
func (b Brush) Rect(frame Rect) {
	numbers := [4]float64{frame.X, frame.Y, frame.Width, frame.Height}
	if color, ok := b.codes("Rect", "", numbers[:]...); ok {
		b.pen.drawing.Rect(color, b.color.opacity(), b.line, numbers)
	}
}

// RoundRect is a rectangle with round corners, whose radius is at most half of the
// shorter side.
func (b Brush) RoundRect(frame Rect, radius float64) {
	numbers := [4]float64{frame.X, frame.Y, frame.Width, frame.Height}
	if color, ok := b.codes("RoundRect", "", frame.X, frame.Y, frame.Width, frame.Height,
		radius); ok {
		b.pen.drawing.RoundRect(color, b.color.opacity(), b.line, numbers, radius)
	}
}

// Circle is a circle around a point.
func (b Brush) Circle(x, y, radius float64) {
	if color, ok := b.codes("Circle", "", x, y, radius); ok {
		b.pen.drawing.Circle(color, b.color.opacity(), b.line, [2]float64{x, y}, radius)
	}
}

// Polyline is lines from point to point, with round joints. Filled, it is a
// [Brush.Polygon].
func (b Brush) Polyline(points []Point) {
	if color, all, ok := b.points("Polyline", points); ok {
		b.pen.drawing.Polyline(color, b.color.opacity(), b.line, all)
	}
}

// Polygon is lines from point to point and back to the first, with round joints.
func (b Brush) Polygon(points []Point) {
	if color, all, ok := b.points("Polygon", points); ok {
		b.pen.drawing.Polygon(color, b.color.opacity(), b.line, all)
	}
}

// points are those of one more shape, as the drawing takes them.
func (b Brush) points(method string, points []Point) ([2]float64, [][2]float64, bool) {
	numbers := make([]float64, 0, 2*len(points))
	all := make([][2]float64, len(points))
	for i, one := range points {
		numbers = append(numbers, one.X, one.Y)
		all[i] = [2]float64{one.X, one.Y}
	}
	color, ok := b.codes(method, "", numbers...)
	return color, all, ok
}

// Text is a text, whose upper left corner is there. Its size is that of [Pen.TextSize].
func (b Brush) Text(x, y float64, text string) {
	if color, ok := b.codes("Text", wrongText(text), x, y); ok {
		b.pen.drawing.Text(color, b.color.opacity(), b.line, [2]float64{x, y}, b.pen.textSize,
			text)
	}
}

// glides are the values that glide, by their names.
type glides struct {
	all map[string]*glide
	// The number of this drawing.
	drawing    uint64
	now        float64
	isAnimated bool
	// Whether one of them is on its way, so that another drawing is needed.
	isMoving bool
}

type glide struct {
	from, to, began float64
	// What was drawn last.
	shown float64
	// The drawing that has asked for it last.
	drawing uint64
}

func (g *glides) begin(now float64, isAnimated bool) {
	g.drawing++
	g.now, g.isAnimated, g.isMoving = now, isAnimated, false
}

// glide says false if this drawing has another value of this name already.
func (g *glides) glide(name string, value, seconds float64) (float64, bool) {
	one := g.all[name]
	if one == nil {
		one = &glide{from: value, to: value, began: g.now, shown: value}
		if g.all == nil {
			g.all = map[string]*glide{}
		}
		g.all[name] = one
	}
	if one.to != value {
		if one.drawing == g.drawing {
			return 0, false
		}
		one.from, one.to, one.began = one.shown, value, g.now
	}
	one.drawing = g.drawing
	if one.shown == value || !g.isAnimated || seconds <= 0 || (g.now-one.began)/seconds >= 1 {
		one.shown = value
	} else {
		g.isMoving = true
		// The conversion keeps a processor from making the two steps one that is rounded
		// once: the number is the same in every language.
		way := float64((value - one.from) * max((g.now-one.began)/seconds, 0))
		one.shown = one.from + way
	}
	return one.shown, true
}

// end forgets those that this drawing did not have.
func (g *glides) end() {
	for name, one := range g.all {
		if one.drawing != g.drawing {
			delete(g.all, name)
		}
	}
}

// picture is what a canvas draws, and when.
type picture[T any] struct {
	node      Canvas
	value     *nativane.Computed[T]
	draw      func(pen *Pen, value T)
	glides    glides
	isDrawing bool
	// The room that the last drawing has taken.
	numbers, text int
}

// show draws, if there is a reason to.
func (p *picture[T]) show() {
	// Never within itself, as nothing runs while something is only computed.
	if p.isDrawing {
		return
	}
	p.isDrawing = true
	defer func() { p.isDrawing = false }()
	width, height, time, isAnimated, isOutdated := p.node.view()
	if !isOutdated && !p.glides.isMoving && !p.value.IsOutdated() {
		return
	}
	if width <= 0 || height <= 0 {
		// The platform may not have laid it out yet, but the parts are asked for: the
		// layout of Nativane is done by then.
		width, height, _ = nativane.ExtensionSize(p.node)
	}
	if width <= 0 || height <= 0 {
		return
	}
	// A new one for each drawing, so that one that is kept stays closed.
	pen := &Pen{node: p.node, glides: &p.glides, width: width, height: height}
	pen.drawing = canvasDrawing{make([]float64, 0, p.numbers), make([]byte, 0, p.text)}
	p.glides.begin(time, isAnimated)
	isDone := p.value.Run(func(value T) {
		pen.isOpen = true
		defer func() {
			pen.isOpen = false
			// Only the first error is told, and that of the pen was before a panic.
			if pen.wrong != nil {
				recover()
			}
		}()
		p.draw(pen, value)
	})
	drawing := pen.drawing
	pen.drawing = canvasDrawing{}
	p.numbers, p.text = len(drawing.numbers), len(drawing.text)
	if !pen.isThere() {
		// Only the first error is told, and that of the pen was before every other one.
		if wrong := pen.wrong; wrong != nil {
			nativane.ExtensionReport(p.node, wrong.at, wrong.why)
		} else if isDone {
			p.value.Complain("the drawing has destroyed its canvas")
		}
		return
	}
	p.glides.end()
	if !isDone || pen.wrong != nil {
		// The drawing before stays, until there is another reason to draw.
		p.glides.isMoving = false
		p.node.tried(width, height)
		if wrong := pen.wrong; wrong != nil {
			nativane.ExtensionReport(p.node, wrong.at, wrong.why)
		}
		return
	}
	p.node.draw(&drawing)
	if p.glides.isMoving {
		p.node.animate()
	}
}

// New makes a canvas, which shows what draw draws of the value of a state or a signal.
//
// draw runs when the value has changed, the size, or which part is chosen, and with each
// picture while a [Pen.Glide] is on its way: right before the picture that shows it, so
// it only draws and does not wait for anything. It begins with an empty drawing each
// time. What holds for the function of [nativane.Map] holds for it: it changes no state
// and reads no other one, so combine several with [nativane.Combine]. Nor does it
// destroy the canvas. A panic is an error of the drawing.
//
// A canvas has no size by itself, so give it one, or let it grow:
//
//	level := nativane.NewState(ui, 0.3)
//	ui.Window().Child(canvas.New(ui, level, func(pen *canvas.Pen, level float64) {
//		middle, radius := pen.Width()/2, pen.Height()/2
//		pen.Fill(canvas.Separator).Circle(middle, radius, radius)
//		pen.Fill(canvas.Accent).Circle(middle, radius, radius*level)
//	}).Width(80).Height(80))
func New[T any](ui nativane.UI, value nativane.Signal[T], draw func(pen *Pen, value T)) Canvas {
	node := newCanvas(ui)
	computed := nativane.NewComputed(node, "Draw", value)
	if draw == nil {
		nativane.ExtensionReport(node, nativane.ExtensionHere("Canvas", "Draw"),
			"the function is nil")
		return node
	}
	if !computed.IsUsable() {
		return node
	}
	p := &picture[T]{node: node, value: computed, draw: draw}
	node.onFrame(p.show)
	return nativane.Follow(node, value, func(T) { p.show() })
}
