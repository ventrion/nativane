// A drawing by the application, with parts that the user can choose, for charts, ratings and
// diagrams:
//
//   const level = ui.state(0.3);
//   const meter = canvas(ui, level, (pen, level) => {
//     const middle = pen.width / 2;
//     const radius = pen.height / 2;
//     pen.fill("separator").circle(middle, radius, radius);
//     pen.fill("accent").circle(middle, radius, radius * level);
//   }).width(80).height(80);

export type { Rect } from "nativane";
export { Canvas } from "./generated.ts";
export { Brush, canvas, Pen } from "./pen.ts";
export type { Color, Size } from "./pen.ts";
