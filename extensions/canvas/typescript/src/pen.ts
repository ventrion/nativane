// What an application draws with, written by hand on what is generated.

import { types } from "node:util";

import type { Rect, Signal, Ui } from "nativane";
import { Call, Computed, number as numbers, report } from "nativane/extension";

import { Canvas, CanvasDrawing } from "./generated.ts";

// The largest place and size, on each side of 0, and the largest font, as the library
// has them.
const MOST_PLACE = 16777216;
const MOST_FONT = 8192;

/** The size that a text has, in logical pixels. */
export interface Size {
  readonly width: number;
  readonly height: number;
}

/**
 * A colour: a role, which follows the look of the platform, light or dark, without another
 * drawing, or one of your own, for a light and for a dark look, each as `0xRRGGBB`.
 */
export type Color =
  /** What is chosen or stands out. */
  | "accent"
  /** A text. */
  | "text"
  /** What steps back: a remark, or a bar that is not chosen. */
  | "muted"
  /** What is behind the canvas. */
  | "background"
  /** A thin line between things. */
  | "separator"
  | { readonly light: number; readonly dark: number };

/** A colour as the numbers of the drawing. */
type Codes = readonly [light: number, dark: number];

const ROLES: ReadonlyMap<unknown, Codes> = new Map(
  ["accent", "text", "muted", "background", "separator"]
    .map((role, at) => [role, [-at - 1, -at - 1]]),
);

const NO_COLOR =
  'a colour is a role such as "accent", or { light: 0xRRGGBB, dark: 0xRRGGBB }';

/** The numbers of a colour, or why it is none. */
function codesOf(color: Color): Codes | string {
  if (typeof color !== "object" || color === null) return ROLES.get(color) ?? NO_COLOR;
  const { light, dark } = color;
  if (typeof light !== "number" || typeof dark !== "number") return NO_COLOR;
  for (const one of [light, dark]) {
    if (!(Number.isInteger(one) && one >= 0 && one <= 0xffffff)) {
      const hex = `${one < 0 ? "-" : ""}0x${Math.abs(one).toString(16)}`;
      return `${hex} is no colour of the form 0xRRGGBB`;
    }
  }
  return [light * 256 + 255, dark * 256 + 255];
}

// Whether the library takes it as a place or a size. A text such as "5" would pass the
// comparisons alone.
function fits(number: unknown): boolean {
  return typeof number === "number" && number >= -MOST_PLACE && number <= MOST_PLACE;
}

// Each of these says why one cannot draw with it, or nothing.

/** What is no number or text is named by its type, as it may be what the user has typed. */
function wrongNumber(ui: Ui, number: unknown): string {
  if (typeof number !== "number") return `${ui.app_.shown(number)} is no number to draw with`;
  return Number.isFinite(number) ? "" : `${numbers.text(number)} is no number to draw with`;
}

function wrongPlaces(ui: Ui, ...places: unknown[]): string {
  for (const place of places) {
    const why = wrongNumber(ui, place);
    if (why) return why;
    if (!fits(place)) {
      return `${numbers.text(place)} is too large to draw with: a place or a size is at ` +
        `most ${MOST_PLACE}`;
    }
  }
  return "";
}

function wrongFont(ui: Ui, size: number): string {
  const why = wrongNumber(ui, size);
  if (why) return why;
  if (size >= 0 && size <= MOST_FONT) return "";
  const font = `a font cannot have the size ${numbers.text(size)}`;
  return size < 0 ? font : `${font}: it is at most ${MOST_FONT}`;
}

function wrongText(ui: Ui, text: unknown): string {
  if (typeof text !== "string") return `${ui.app_.shown(text)} is no text to draw with`;
  return text.isWellFormed() ? "" : `the text is not UTF-8: ${JSON.stringify(text)}`;
}

/** What is no frame has no numbers, which the error says. */
const NO_FRAME = {} as Rect;

/**
 * Draws shapes with one paint. `Pen.fill` and `Pen.stroke` make it.
 *
 * A shape that is less than nothing wide or high shows nothing, as it comes of itself in a
 * small window. Like the pen, it is only for the call of `draw`: one that is kept shows
 * nothing.
 */
export class Brush {
  readonly #pen: Pen;
  /** That of this call of `draw`, so that a brush that is kept draws nowhere. */
  readonly #drawing: CanvasDrawing;
  readonly #codes: Codes;
  readonly #opacity: number;
  /** The width of the line, or below 0 to fill. */
  readonly #line: number;
  /** Why the paint cannot be used, as its colour is none, or nothing. */
  readonly #noColor: string;
  /** What is wrong with the paint is told by the shape that is drawn with it. */
  readonly #isFine: boolean;

  constructor(pen: Pen, color: Color, opacity: number, line: number) {
    this.#pen = pen;
    this.#drawing = pen.drawing_;
    const codes = codesOf(color);
    this.#noColor = typeof codes === "string" ? codes : "";
    this.#codes = typeof codes === "string" ? [0, 0] : codes;
    this.#opacity = opacity;
    this.#line = line;
    this.#isFine = !this.#noColor && Number.isFinite(opacity) && fits(line);
  }

  /** A rectangle. */
  rect(frame: Rect): void {
    const { x, y, width, height } = frame ?? NO_FRAME;
    if (this.#isFine && fits(x) && fits(y) && fits(width) && fits(height)) {
      this.#drawing.rect(this.#codes, this.#opacity, this.#line, [x, y, width, height]);
    } else {
      this.#refuse("rect", wrongPlaces(this.#pen.ui_, x, y, width, height));
    }
  }

  /** A rectangle with round corners, whose radius is at most half of the shorter side. */
  roundRect(frame: Rect, radius: number): void {
    const { x, y, width, height } = frame ?? NO_FRAME;
    if (this.#isFine && fits(x) && fits(y) && fits(width) && fits(height) && fits(radius)) {
      this.#drawing.roundRect(
        this.#codes,
        this.#opacity,
        this.#line,
        [x, y, width, height],
        radius,
      );
    } else {
      this.#refuse("roundRect", wrongPlaces(this.#pen.ui_, x, y, width, height, radius));
    }
  }

  /** A circle around a point. */
  circle(x: number, y: number, radius: number): void {
    if (this.#isFine && fits(x) && fits(y) && fits(radius)) {
      this.#drawing.circle(this.#codes, this.#opacity, this.#line, [x, y], radius);
    } else {
      this.#refuse("circle", wrongPlaces(this.#pen.ui_, x, y, radius));
    }
  }

  /** Lines from point to point, with round joints. Filled, it is a `polygon`. */
  polyline(points: readonly (readonly [x: number, y: number])[]): void {
    if (this.#takes("polyline", points)) {
      this.#drawing.polyline(this.#codes, this.#opacity, this.#line, points);
    }
  }

  /** Lines from point to point and back to the first, with round joints. */
  polygon(points: readonly (readonly [x: number, y: number])[]): void {
    if (this.#takes("polygon", points)) {
      this.#drawing.polygon(this.#codes, this.#opacity, this.#line, points);
    }
  }

  /** A text, whose upper left corner is there. Its size is that of `Pen.textSize`. */
  text(x: number, y: number, text: string): void {
    const why = wrongText(this.#pen.ui_, text);
    if (this.#isFine && !why && fits(x) && fits(y)) {
      this.#drawing.text(
        this.#codes,
        this.#opacity,
        this.#line,
        [x, y],
        this.#pen.textSize_,
        text,
      );
    } else {
      this.#refuse("text", why || wrongPlaces(this.#pen.ui_, x, y));
    }
  }

  #takes(method: string, points: readonly (readonly [x: number, y: number])[]): boolean {
    const ui = this.#pen.ui_;
    if (!Array.isArray(points)) {
      this.#refuse(method, `${ui.app_.shown(points)} is no list of points`);
      return false;
    }
    for (let at = 0; at < points.length; at += 1) {
      const point = points[at];
      if (!Array.isArray(point)) {
        this.#refuse(method, `${ui.app_.shown(point)} is no point to draw with`);
        return false;
      }
      if (!(fits(point[0]) && fits(point[1]))) {
        this.#refuse(method, wrongPlaces(ui, point[0], point[1]));
        return false;
      }
    }
    if (!this.#isFine) this.#refuse(method, "");
    return this.#isFine;
  }

  /** `why` says what is wrong with the shape itself, if something is, else it is the paint. */
  #refuse(method: string, why: string): void {
    const pen = this.#pen;
    // A brush that was kept from a drawing before says nothing about this one.
    if (this.#drawing !== pen.drawing_) return;
    pen.refuse_(
      method,
      why || wrongNumber(pen.ui_, this.#opacity) || wrongPlaces(pen.ui_, this.#line) ||
        this.#noColor,
    );
  }
}

interface Glide {
  start: number;
  end: number;
  began: number;
  /** What was drawn last. */
  shown: number;
  /** The drawing that has asked for it last. */
  drawing: number;
}

/** The values that glide, by their names. */
class Glides {
  readonly #all = new Map<string, Glide>();
  #drawing = 0;
  #now = 0;
  #isAnimated = false;
  /** Whether one of them is on its way, so that another drawing is needed. */
  isMoving = false;

  begin(now: number, isAnimated: boolean): void {
    this.#drawing += 1;
    this.#now = now;
    this.#isAnimated = isAnimated;
    this.isMoving = false;
  }

  /** Nothing if this drawing has another value of this name already. */
  glide(name: string, value: number, seconds: number): number | undefined {
    const now = this.#now;
    let glide = this.#all.get(name);
    if (glide === undefined) {
      glide = { start: value, end: value, began: now, shown: value, drawing: 0 };
      this.#all.set(name, glide);
    }
    if (glide.end !== value) {
      if (glide.drawing === this.#drawing) return undefined;
      glide.start = glide.shown;
      glide.end = value;
      glide.began = now;
    }
    glide.drawing = this.#drawing;
    const done = (now - glide.began) / seconds;
    if (glide.shown === value || !this.#isAnimated || seconds <= 0 || done >= 1) {
      glide.shown = value;
    } else {
      this.isMoving = true;
      glide.shown = glide.start + (value - glide.start) * Math.max(done, 0);
    }
    return glide.shown;
  }

  /** Forgets those that this drawing did not have. */
  end(): void {
    for (const [name, glide] of this.#all) {
      if (glide.drawing !== this.#drawing) this.#all.delete(name);
    }
  }
}

/**
 * Draws on a canvas, each shape on top of those before it. All places and sizes are in
 * logical pixels, from the upper left corner of the canvas. What lies beyond its edge is not
 * seen.
 *
 * A number that is infinite or none is an error, which names the line, and the drawing before
 * stays. So it is with a place or a size of more than 16777216 on either side of 0, a font of
 * more than 8192, a text with halves of surrogate pairs, and a value of another type.
 *
 * It is only for the call of `draw` that gets it. After that it does nothing: `measure` is 0,
 * `part` is false and `glide` is the value that it is given.
 */
export class Pen {
  // What ends in `_` is for the package alone.
  readonly ui_: Ui;
  readonly node_: Canvas;
  /** Whether `draw` has it. */
  isOpen_ = false;
  width_ = 0;
  height_ = 0;
  textSize_ = 0;
  drawing_ = new CanvasDrawing();
  readonly glides_ = new Glides();
  /** The first call that was wrong, and why. */
  wrong_: readonly [call: Call, why: string] | undefined;

  constructor(ui: Ui, node: Canvas) {
    this.ui_ = ui;
    this.node_ = node;
  }

  /** The width of the canvas. */
  get width(): number {
    return this.width_;
  }

  /** The height of the canvas. */
  get height(): number {
    return this.height_;
  }

  /**
   * Fills the next shape: `pen.fill("accent").rect(bar)`. `opacity` says how much of the
   * colour covers what is below: 0 is nothing and 1 the whole colour.
   */
  fill(color: Color, opacity = 1): Brush {
    return new Brush(this, color, opacity, -1);
  }

  /**
   * Draws the outline of the next shape, with a line of this width. Half of it is on each
   * side of the edge.
   */
  stroke(color: Color, width: number, opacity = 1): Brush {
    // Below 0 is what fills. A line that is less than nothing wide is none.
    return new Brush(this, color, opacity, width < 0 ? 0 : width);
  }

  /**
   * The size of the font of the texts that follow. At first it is that of a label, to which
   * 0 returns.
   */
  textSize(size: number): void {
    if (!this.isOpen_) return;
    const why = wrongFont(this.ui_, size);
    if (why) this.refuse_("textSize", why);
    else this.textSize_ = size;
  }

  /** The size that this text has. */
  measure(text: string): Size {
    if (!this.isOpen_) return { width: 0, height: 0 };
    const why = wrongText(this.ui_, text);
    if (why) this.refuse_("measure", why);
    else if (this.isThere_()) return this.node_.measure_(text, this.textSize_);
    return { width: 0, height: 0 };
  }

  /**
   * Makes a place in the drawing a part that the user can choose, with a click, the arrow
   * keys or a screen reader, as an option of a radio group. The name is the value of the
   * canvas then, and `text` is what people hear of the part.
   *
   * Returns whether it is the chosen one. It shows nothing by itself, but the ring of the
   * focus.
   */
  part(name: string, text: string, frame: Rect): boolean {
    if (!this.isOpen_) return false;
    const { x, y, width, height } = frame ?? NO_FRAME;
    const why = wrongPlaces(this.ui_, x, y, width, height) ||
      wrongText(this.ui_, name) || wrongText(this.ui_, text);
    if (why) {
      this.refuse_("part", why);
      return false;
    }
    this.drawing_.part(name, text, [x, y, width, height]);
    return this.isThere_() && this.node_.isChosen_(name);
  }

  /**
   * `value`, or a number on the way there: when a value of this name is another one than in
   * the drawing before, it goes there evenly within so many seconds. It ends at the value
   * exactly.
   *
   * The first value of a name is there at once, and so is each while nobody can see the
   * canvas or the user has switched animations off.
   */
  glide(name: string, value: number, seconds: number): number {
    if (!this.isOpen_) return value;
    const why = wrongNumber(this.ui_, value) || wrongNumber(this.ui_, seconds) ||
      wrongText(this.ui_, name);
    if (why) {
      this.refuse_("glide", why);
      return value;
    }
    const now = this.glides_.glide(name, value, seconds);
    if (now === undefined) {
      this.refuse_("glide", `the name "${name}" has two values in this drawing`);
      return value;
    }
    return now;
  }

  /** Whether the drawing has not destroyed its canvas. */
  isThere_(): boolean {
    // Of what every handle of an extension has, but for its own methods alone.
    return this.node_["_computedSize"]() !== undefined;
  }

  takeWrong_(): readonly [call: Call, why: string] | undefined {
    const wrong = this.wrong_;
    this.wrong_ = undefined;
    return wrong;
  }

  /** Keeps why a call cannot be done. The first one counts. */
  refuse_(method: string, why: string): void {
    if (this.isOpen_ && this.wrong_ === undefined) {
      this.wrong_ = [new Call(`Pen.${method}`), why];
    }
  }
}

/** What a canvas draws, and when. */
class Picture<T> {
  readonly #ui: Ui;
  readonly #pen: Pen;
  readonly #value: Computed<T>;
  #isDrawing = false;

  constructor(pen: Pen, value: Computed<T>) {
    this.#ui = pen.ui_;
    this.#pen = pen;
    this.#value = value;
  }

  /** Draws, if there is a reason to. */
  show(): void {
    // Never within itself, as nothing runs while something is only computed.
    if (this.#isDrawing) return;
    this.#isDrawing = true;
    try {
      this.#show();
    } finally {
      this.#isDrawing = false;
    }
  }

  #show(): void {
    const pen = this.#pen;
    const value = this.#value;
    const node = pen.node_;
    const glides = pen.glides_;
    const view = node.view_();
    if (!(view.isOutdated || glides.isMoving || value.isOutdated)) return;
    let { width, height } = view;
    if (width <= 0 || height <= 0) {
      // The platform may not have laid it out yet, but the parts are asked for: the layout
      // of Nativane is done by then.
      [width, height] = node["_computedSize"]() ?? [0, 0];
    }
    if (width <= 0 || height <= 0) return;
    pen.width_ = width;
    pen.height_ = height;
    pen.textSize_ = 0;
    pen.drawing_ = new CanvasDrawing();
    pen.wrong_ = undefined;
    glides.begin(view.time, view.isAnimated);
    pen.isOpen_ = true;
    let isDone: boolean;
    try {
      isDone = value.run(pen);
    } finally {
      pen.isOpen_ = false;
    }
    const drawing = pen.drawing_;
    pen.drawing_ = new CanvasDrawing();
    const wrong = pen.takeWrong_();
    if (!pen.isThere_()) {
      // Only the first error is told, and that of the pen was before every other one. An
      // exception without one has been told already.
      if (wrong) report(this.#ui, ...wrong);
      else if (isDone) value.complain("the drawing has destroyed its canvas");
      return;
    }
    glides.end();
    if (!isDone || wrong) {
      // The drawing before stays, until there is another reason to draw.
      glides.isMoving = false;
      node.tried_(width, height);
      if (wrong) report(this.#ui, ...wrong);
      return;
    }
    node.draw_(drawing);
    if (glides.isMoving) node.animate_();
  }
}

/**
 * `draw`, whose exception is no second error: the first one of a drawing is told, and if the
 * pen has one already, that was before. So it is with the promise of an `async` function.
 */
function firstAlone<T>(draw: (pen: Pen, value: T) => unknown): (pen: Pen, value: T) => unknown {
  return (pen, value) => {
    let result: unknown;
    try {
      result = draw(pen, value);
    } catch (thrown) {
      if (pen.wrong_ === undefined) throw thrown;
      return undefined;
    }
    if (pen.wrong_ === undefined || !types.isPromise(result)) return result;
    result.catch(() => {});
    return undefined;
  };
}

/**
 * Makes a canvas, which shows what `draw` draws of the value of a state or a signal. It gets
 * a pen and the value, and what it returns is not used.
 *
 * `draw` runs when the value has changed, the size, or which part is chosen, and with each
 * picture while a `Pen.glide` is on its way: right before the picture that shows it, so it
 * only draws and does not wait for anything, and it cannot be `async`. It begins with an
 * empty drawing each time. What holds for the function of `Signal.map` holds for it: it
 * changes no state and reads no other one, so `combine` several. Nor does it destroy the
 * canvas. What it throws is an error of the drawing.
 *
 * A canvas has no size by itself, so give it one, or let it `grow`:
 *
 * ```ts
 * const level = ui.state(0.3);
 * const meter = canvas(ui, level, (pen, level) => {
 *   const middle = pen.width / 2;
 *   const radius = pen.height / 2;
 *   pen.fill("separator").circle(middle, radius, radius);
 *   pen.fill("accent").circle(middle, radius, radius * level);
 * }).width(80).height(80);
 * ```
 */
export function canvas<T>(
  ui: Ui,
  signal: Signal<T>,
  draw: (pen: Pen, value: T) => void,
): Canvas {
  const node = new Canvas(ui);
  // What is no function is left as it is, for the error that says so.
  const drawing = typeof draw === "function" ? firstAlone(draw) : draw;
  const value = new Computed<T>(ui, "Canvas", "draw", signal, drawing);
  if (value.signal !== undefined) {
    const picture = new Picture(new Pen(ui, node), value);
    node.onFrame_(() => picture.show());
    node.follow(value.signal, () => picture.show());
  }
  return node;
}
