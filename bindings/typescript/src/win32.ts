// What only Windows has: `import { control } from "nativane/win32"`.

import { Call } from "./errors.ts";
import { NO_HOST } from "./host.ts";
import { native } from "./native.ts";
import type { UiBase } from "./ui.ts";
import { textOf } from "./values.ts";

/**
 * Makes a control of Windows for `NativeHost.content`, and returns its `HWND`: a window of a class
 * that is registered, such as `"SysMonthCal32"` or `"Edit"`, with the styles of the class that are
 * given here. With `WS_TABSTOP`, Tab stops at it. Its natural size is this one, in logical pixels,
 * or later one of `SetWindowPos`.
 *
 * ```ts
 * const WS_TABSTOP = 0x00010000;
 * const calendar = control(ui, "SysMonthCal32", "", WS_TABSTOP, 230, 165);
 * ui.nativeHost().content(calendar);
 * ```
 *
 * The class is one of Windows or of comctl32, or one that the program has registered with its own
 * module, `GetModuleHandle(NULL)`; a class that another DLL registers has to be `CS_GLOBALCLASS`.
 *
 * It has the current look without a manifest of the application. What it tells its parent, such as
 * `WM_NOTIFY` and `WM_COMMAND`, comes back to it with `OCM__BASE` added to the number of the
 * message, for a procedure of `SetWindowSubclass`.
 *
 * The window belongs to the application. A host that lets it go, also because its node is
 * destroyed or the application ends, leaves it as a child of `HWND_MESSAGE`, which
 * `DestroyWindow` destroys. A window of any other origin can be content too, if it is a child
 * window (`WS_CHILD`) of the thread of the application whose parent is `HWND_MESSAGE`.
 *
 * If Windows does not make it, that is an error like any other, and the result is `0n`, which a
 * NativeHost refuses too.
 */
export function control(
  ui: UiBase,
  className: string,
  text: string,
  style: number,
  width: number,
  height: number,
): bigint {
  const app = ui.app_;
  if (app.isOver) return 0n;
  const call = new Call("win32.control");
  let made: bigint | undefined;
  try {
    const texts = [textOf(className), textOf(text)] as const;
    made = native.win32Control(app.handle, ...texts, style, width, height);
  } catch (error) {
    const { message } = error as Error;
    app.report(call.error(`takes two texts, and numbers for the style and the size: ${message}`));
    return 0n;
  }
  if (made === undefined) app.report(call.error(NO_HOST));
  else if (made === 0n) app.refused(call);
  return made ?? 0n;
}
