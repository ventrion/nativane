# A Rust core without platform dependencies

The core holds the tree, properties, signals, layout and inspection, and compiles to native code and WebAssembly. It has no dependency on an operating system, GUI or browser crate; platform types appear only in backend crates. This rules out convenient shortcuts such as storing a native handle on a node, and in return one implementation defines the behaviour on every platform.
