# Extensions in TypeScript are called with koffi

An extension is a shared library with a C ABI (ADR 0035). TypeScript needs something to call it with. Section 11 of the architecture document says what holds; this says why.

## Decisions

**The package of an extension depends on koffi.** koffi is a foreign function interface for Node, under the MIT licence, at exactly 3.6.0. It is prebuilt, so nothing is compiled when a package is installed or made, as with ctypes in Python. The package `nativane` does not depend on it, which a test of the release sees to.

**One generated file names it.** `ffi.ts` in each package implements a small interface of `nativane/extension` with koffi: open a library by its path, a function by its name and types, a callback with its types, and a text from an address and a length. The binding, the generated handles and what is written by hand know only that.

**A callback is shared, and an instance is a number.** koffi has room for 8192 callbacks, and what happens when a released one is called is not defined. So a library has one callback for each signature, which it never releases, and `user_data` is a number that is looked up. A call that comes late finds nothing.

**A library stays until the process ends.** koffi closes what it has loaded when Node takes its environment down: at the end of a worker, and at that of the program before the process is over. A library that has threads may not go before them. In WebKit one wakes up with each picture of the screen, and without its code it ended the process with a crash after the last window had closed, in one of four to one of twenty runs. Where the system then writes the memory of the process to a file, that took up to two minutes, in which the program seemed not to end. GTK and Windows also keep the types and the classes of windows that a library has registered. So the binding opens each library once more, in its addon, and never closes it. C++, Go and Rust link theirs, and Python and .NET close none.

## What speaks against it

- One maintainer.
- About 6 MB in the project of an application that uses an extension.
- It runs C on a stack of its own, where the functions of our addon cannot call JavaScript. A turn that runs while a function called with koffi has a loop of the platform loses what it calls, and the application gets an error for it. That does not happen within a handler, which is in a turn already, but in a timer of Node or after an `await`. No function of our extensions has such a loop, and the architecture forbids it. What was lost cannot be called later: the library has given it its turn, and wants the answer of some at once.
- A wrong signature crashes the process. The generator writes the signatures from the description that the header is made from, and no one writes one by hand.

## What was rejected

**An addon in C, generated for each extension.** Every author would have to compile it for each platform.

**`node:ffi`.** Node 26.15 has it without a flag, but it is experimental, and Node 24, which the binding promises, does not have it.

## Later

Once `node:ffi` is stable and Node 24 is no longer supported, the generator writes `ffi.ts` with it, and the packages drop koffi. It has to do what the interface says, also for callbacks from another thread and for the end of a worker, which the tests of the bindings look at. Nothing else changes.
