// The rating in TypeScript: the file in C, or in Objective-C on macOS, as a library beside the
// program. JavaScript cannot call C by itself, so the package koffi does.
//
// Build the library once, in the directory of the program. On Linux:
//
//   cc -shared -fPIC -O2 stars_gtk.c -o libstars.so $(pkg-config --cflags --libs gtk4) -lm
//
// On Windows, in the prompt of Visual Studio:
//
//   cl /LD /O2 stars_win32.c /link /EXPORT:stars_new /EXPORT:stars_show /EXPORT:stars_enable ^
//       /OUT:stars.dll comctl32.lib gdi32.lib gdiplus.lib ole32.lib oleacc.lib uuid.lib ^
//       uxtheme.lib user32.lib
//
// On macOS:
//
//   clang -dynamiclib -fobjc-arc -O2 stars_appkit.m -o libstars.dylib -framework AppKit

import process from "node:process";
import { fileURLToPath } from "node:url";

import koffi from "koffi";

const file = process.platform === "win32" ? "stars.dll"
  : process.platform === "darwin" ? "libstars.dylib" : "libstars.so";
const library = koffi.load(fileURLToPath(new URL(file, import.meta.url)));
const CHANGED = koffi.pointer(koffi.proto("void", ["void *", "int"]));
const GONE = koffi.pointer(koffi.proto("void", ["void *"]));
const starsNew = library.func("stars_new", "void *", ["str", CHANGED, "void *", GONE]);
const starsShow = library.func("stars_show", "void", ["void *", "int"]);
const starsEnable = library.func("stars_enable", "void", ["void *", "int"]);

// Releasing a function that C may still call is not defined. So there is one of each for all
// ratings, which are told apart by a number.
const handlers = new Map<bigint, (value: number) => void>();
let last = 0n;
const changed = koffi.register(
  (number: bigint, value: number) => handlers.get(number)?.(value),
  CHANGED,
);
const gone = koffi.register((number: bigint) => void handlers.delete(number), GONE);

export class Stars {
  /** The address of the widget, for the content of a NativeHost. */
  readonly widget: bigint;

  /** `onChange` is called when the user has changed the value. */
  constructor(name: string, onChange: (value: number) => void) {
    last += 1n;
    handlers.set(last, onChange);
    this.widget = starsNew(name, changed, last, gone) as bigint;
  }

  /** Shows a value, without a call of `onChange`. */
  show(value: number): void {
    starsShow(this.widget, value);
  }

  enable(on: boolean): void {
    starsEnable(this.widget, on ? 1 : 0);
  }
}
