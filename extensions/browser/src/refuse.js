// In the world of every page and of every frame inside one, before its own scripts, on
// macOS: a page gets no camera, no microphone and no screen. This is the second line: the
// setting `mediaDevicesEnabled` in `appkit.rs` takes them out of each document, also the empty
// one that a frame begins with, which no script reaches. This is for a WebKit without it.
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
