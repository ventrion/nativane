// A page of the web, or HTML of the application, shown by the engine of the platform.
// Experimental: its functions may change.
//
//   const page = browser(ui).address("https://example.org").grow(1);
//   page.onError((why) => problem.set(why));
//
// On Linux the system needs WebKitGTK 6.0. There is no library for Windows yet.

import { library_ } from "./generated.ts";

export { Browser, browser } from "./generated.ts";

const INSTALL = "The browser view needs WebKitGTK 6.0: install libwebkitgtk-6.0-4 on Debian and " +
  "Ubuntu, or webkitgtk6.0 on Fedora";
// The two libraries of WebKitGTK. The loader names the one that it misses first.
library_.missing = { "libwebkitgtk-6.0": INSTALL, "libjavascriptcoregtk-6.0": INSTALL };
