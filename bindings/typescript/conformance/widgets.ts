// Widgets of the platform, made as an application makes them: with the functions of the
// platform, which a package for calling libraries in C reaches.

import process from "node:process";

import koffi from "koffi";
import type { Ui } from "nativane";
import { control } from "nativane/win32";

/** What differs from platform to platform. Each widget is given by its address. */
export interface Widgets {
  /** One that only shows something. */
  drawing(ui: Ui): bigint;
  /** One that takes the focus. */
  field(ui: Ui): bigint;
  /** What the widget is in, or nothing. A window of Windows always has a parent, so there it is
   * one only if it is another than at first. */
  parentOf(widget: bigint): bigint | null;
  /** An object that is no widget. */
  other(): bigint;
}

type Pointer = bigint | null;

function gtk(): Widgets {
  const library = koffi.load("libgtk-4.so.1");
  const make = (name: string) => library.func(`void *${name}(void)`) as () => bigint;
  const [drawing, field] = [make("gtk_drawing_area_new"), make("gtk_entry_new")];
  const other = make("gtk_builder_new");
  const parentOf = library.func("void *gtk_widget_get_parent(void *widget)");
  return { drawing, field, other, parentOf: (widget) => parentOf(widget) as Pointer };
}

/** The classes of AppKit, which the library of Nativane has loaded. */
function appkit(): Widgets {
  const library = koffi.load("/usr/lib/libobjc.A.dylib");
  const classOf = library.func("void *objc_getClass(const char *name)");
  const selector = library.func("void *sel_registerName(const char *name)");
  const send = library.func("void *objc_msgSend(void *object, void *selector)");
  // Nobody releases them, as the program ends soon.
  const make = (name: string) => () => send(classOf(name), selector("new")) as bigint;
  return {
    drawing: make("NSView"),
    field: make("NSTextField"),
    other: make("NSObject"),
    parentOf: (view) => send(view, selector("superview")) as Pointer,
  };
}

function win32(): Widgets {
  const WS_TABSTOP = 0x00010000;
  const user32 = koffi.load("user32.dll");
  const parentOf = user32.func("void *__stdcall GetAncestor(void *window, uint32_t flags)");
  const GA_PARENT = 1;
  let first: Pointer = null;
  const make = (ui: Ui, name: string, style: number) => {
    const window = control(ui, name, "", style, 100, 20);
    first ??= parentOf(window, GA_PARENT) as Pointer;
    return window;
  };
  return {
    drawing: (ui) => make(ui, "Static", 0),
    field: (ui) => make(ui, "Edit", WS_TABSTOP),
    other: () => 3n,
    parentOf: (window) => {
      const parent = parentOf(window, GA_PARENT) as Pointer;
      return parent === first ? null : parent;
    },
  };
}

/** Only when they are needed, as the other scenarios run without them. */
export function widgets(): Widgets {
  if (process.platform === "win32") return win32();
  return process.platform === "darwin" ? appkit() : gtk();
}
