// The crystal in TypeScript: the file in C, or in Objective-C on macOS, as a library beside
// the program. JavaScript cannot call C by itself, so the package koffi does.
//
// Build the library once, in the directory of the program. On Linux:
//
//   cc -shared -fPIC -O2 solid_gtk.c -o libsolid.so $(pkg-config --cflags --libs gtk4 epoxy) -lm
//
// On Windows, in the prompt of Visual Studio:
//
//   cl /LD /O2 solid_win32.c /link /EXPORT:solid_new /EXPORT:solid_show /EXPORT:solid_paint ^
//       /EXPORT:solid_turn /OUT:solid.dll d3d11.lib d3dcompiler.lib dxgi.lib dxguid.lib ^
//       gdi32.lib user32.lib
//
// On macOS:
//
//   clang -dynamiclib -fobjc-arc -O2 solid_appkit.m -o libsolid.dylib \
//       -framework AppKit -framework Metal -framework MetalKit

import process from "node:process";
import { fileURLToPath } from "node:url";

import koffi from "koffi";

// snippet: library
const file = process.platform === "win32" ? "solid.dll"
  : process.platform === "darwin" ? "libsolid.dylib" : "libsolid.so";
const library = koffi.load(fileURLToPath(new URL(file, import.meta.url)));
const TURNED = koffi.pointer(koffi.proto("void", ["void *", "double"]));
const GONE = koffi.pointer(koffi.proto("void", ["void *"]));
const solidNew = library.func("solid_new", "void *", ["str", TURNED, "void *", GONE]);
const solidShow = library.func("solid_show", "void", ["void *", "double"]);
const solidPaint = library.func("solid_paint", "void", ["void *", "float", "float", "float"]);
const solidTurn = library.func("solid_turn", "void", ["void *", "int"]);

// Releasing a function that C may still call is not defined. So there is one of each for all
// crystals, which are told apart by a number.
const handlers = new Map<bigint, (angle: number) => void>();
let last = 0n;
const turned = koffi.register(
  (number: bigint, angle: number) => handlers.get(number)?.(angle),
  TURNED,
);
const gone = koffi.register((number: bigint) => void handlers.delete(number), GONE);

export class Solid {
  /** The address of the widget, for the content of a NativeHost. */
  readonly widget: bigint;

  /** `onTurn` is called when it has been turned, by the user or by itself. */
  constructor(name: string, onTurn: (angle: number) => void) {
    last += 1n;
    handlers.set(last, onTurn);
    this.widget = solidNew(name, turned, last, gone) as bigint;
  }

  show(angle: number): void {
    solidShow(this.widget, angle);
  }

  /** Each part of the color is between 0 and 1. */
  paint(red: number, green: number, blue: number): void {
    solidPaint(this.widget, red, green, blue);
  }

  /** Whether it turns by itself. */
  turn(on: boolean): void {
    solidTurn(this.widget, on ? 1 : 0);
  }
}
// end: library
