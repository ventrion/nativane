// In the world of the page, before its own scripts: what the HTML of the application has
// for messages. PAGE is the address of that HTML, which no other page has, and LONGEST the
// length of a text that both engines take.
(() => {
  "use strict";
  if (location.href !== PAGE) return;
  const waiting = [];
  let hear = null;
  const give = () => {
    while (hear && waiting.length > 0) {
      const text = waiting.shift();
      try {
        hear(text);
      } catch (error) {
        reportError(error);
      }
    }
  };
  document.addEventListener("nativane-receive", (event) => {
    waiting.push(event.detail);
    give();
  });
  globalThis.nativane = {
    send(text) {
      if (typeof text !== "string") throw new TypeError("nativane.send takes a text");
      if (text.includes("\0")) throw new TypeError("nativane.send takes no NUL");
      if (text.length > LONGEST) throw new RangeError("nativane.send takes LONGEST characters");
      document.dispatchEvent(new CustomEvent("nativane-send", { detail: text }));
    },
    get onmessage() {
      return hear;
    },
    set onmessage(handler) {
      hear = typeof handler === "function" ? handler : null;
      queueMicrotask(give);
    },
  };
})();
