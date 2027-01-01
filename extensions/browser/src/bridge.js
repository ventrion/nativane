// In a world of its own, which no script of a page reaches, and in no frame inside the page:
// between `page.js` and the application. PAGE is as there.
(() => {
  "use strict";
  if (location.href !== PAGE) return;
  const tell = (text) => {
    const message = JSON.stringify(["html", PAGE, text]);
    window.webkit.messageHandlers.nativane.postMessage(message);
  };
  document.addEventListener("nativane-send", (event) => {
    if (typeof event.detail === "string") tell(event.detail);
  });
  globalThis.nativaneReceive = (page, text) => {
    if (page !== PAGE) return;
    document.dispatchEvent(new CustomEvent("nativane-receive", { detail: text }));
  };
  // It is there now.
  tell(null);
})();
