# GTK4 and the web are the first two backends

They differ in almost everything: retained widgets against a document, core layout against browser layout, a blocking main loop against one owned by the browser, native code against WebAssembly. An abstraction that fits both is unlikely to be shaped by one platform's habits, and mistakes show up before AppKit and Win32 are built on it. Both can also be tested without a display on Linux.

A headless backend with fixed text metrics is the reference: it makes the core testable without a platform, and defines what the conformance suite expects.
