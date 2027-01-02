// The packages of extensions are outside this directory, so Node would find neither `nativane`
// nor `koffi` from there. They are taken from here. A package is imported after this module, with
// `await import`.

import { registerHooks } from "node:module";

registerHooks({
  resolve(specifier, context, next) {
    const isOurs = /^(nativane|koffi)(\/|$)/.test(specifier);
    return next(specifier, isOurs ? { ...context, parentURL: import.meta.url } : context);
  },
});
