// In the world of `bridge.js`, before all scripts of the page, in no frame: a page says itself
// where it is. Nothing of this can be changed by a script of the page, which has objects of its
// own and cannot replace `location` in either world.
(() => {
  "use strict";
  const tell = () => {
    const message = JSON.stringify(["here", location.href]);
    window.webkit.messageHandlers.nativane.postMessage(message);
  };
  // The engine has kept it as it was, and shows it again. The page can only make up an event
  // that is not trusted.
  addEventListener("pageshow", (event) => {
    if (event.isTrusted && event.persisted) tell();
  }, true);
  tell();
})();
