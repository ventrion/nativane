// In the world of every page and of every frame inside one, before its own scripts, on
// macOS: a page gets no camera, no microphone and no screen. The engine is told to refuse
// them too, but macOS may ask the user before WebKit asks the application.
(() => {
  "use strict";
  const refuse = () => Promise.reject(new DOMException("Refused", "NotAllowedError"));
  const media = globalThis.MediaDevices?.prototype;
  for (const name of ["getUserMedia", "getDisplayMedia"]) {
    if (!media?.[name]) continue;
    const descriptor = { value: refuse, writable: false, configurable: false };
    Object.defineProperty(media, name, descriptor);
  }
})();
