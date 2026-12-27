# Working on Nativane

Read before changing code: [CONTEXT.md](CONTEXT.md) for the terms, [docs/architecture.md](docs/architecture.md) for the contracts, [docs/adr/](docs/adr/) for the reasons.

## Rules

- The architecture document is the source of truth for behaviour, `spec/nativane.toml` for the API. A change to either is made on purpose, in the same change as the code, and named in the hand-back. Do not invent platform-specific behaviour.
- `nativane-core` has no OS, GUI or browser dependency and builds for `wasm32-unknown-unknown`.
- Never edit generated files. Change the spec or the generator and run `cargo xtask gen`.
- The skill and the API references in `skills/nativane/` are generated from the spec and the templates in `docs/reference/`, whose code blocks come from files that the checks compile and run. Change those, not the Markdown. After a change of what the command `nativane` prints, `UPDATE_SESSION=1 scripts/check.sh gtk` writes the transcripts in `docs/reference/session/` again; run `cargo xtask gen` after it.
- Use the terms from CONTEXT.md in code, documentation and messages, not the ones listed under _Avoid_.
- Invalid use of the API returns an error. Library code does not panic, and does not use `unwrap` or `expect` outside tests except where a comment proves it cannot fail.
- `unsafe` needs a `// SAFETY:` comment and belongs in `nativane-ffi` or a backend. The other places are `crates/nativane-inspect/src/socket/windows/calls.rs`, which asks Windows who may use the directory of the sockets (ADR 0016), and the example `dots`, whose field is drawn by a window procedure on Windows and by a class of its own on macOS.
- Prefer an established library to hand-written parsing, layout or encoding.
- A new dependency needs a reason in the hand-back. Its licence must be permissive and compatible with Apache-2.0, the licence of this project.
- Test behaviour through the public interface. Every bug fix starts with a failing test.

## Checks

`scripts/check.sh` runs everything that Linux can. `scripts/check.sh <part>` runs one part: `core`, `gtk` or `web`, or `macos` on a Mac. GTK builds and tests run in the container that the script starts, because GTK4 is not expected on the host.

The host needs Rust with the targets `wasm32-unknown-unknown`, `aarch64-apple-darwin` and `x86_64-pc-windows-msvc`, Node with npm, [uv](https://docs.astral.sh/uv/) for Python, a compiler for C11 and C++20, CMake 3.25 or later, Go 1.24 or later, and rootless podman. A part whose crate does not exist yet is skipped and passes. A failing step prints the end of its log; all logs are under `target/check/`.

A `gtk` or `web` part that runs no test fails, and so does one whose sources declare a test that is not built. The `#[test]`s of `nativane-web` run natively, on the host: a test that only makes sense in a browser is a Playwright spec, not a `#[wasm_bindgen_test]`. Cargo runs with `--locked`, so commit `Cargo.lock` with every dependency change.

The browser tests of `nativane-web` are Playwright specs in `crates/nativane-web/tests/browser/`. The script builds the crate's `cdylib` library and examples, runs `wasm-bindgen` on them and serves the result under `/pkg/`, next to the files in the test directory. Playwright gives the tests real keyboard, pointer and focus input and can also drive the inspection protocol from outside the page, which `wasm-bindgen-test` cannot.

`scripts/run-example.sh gtk|web <example>` builds an example of `nativane`, starts it in the GTK container under the virtual display or as a page in headless Chromium, and prints the `nativane` command that reaches it. `scripts/run-example.sh stop` ends it, and starting it again shows a change of the source.

The crate `nativane` takes the backend of the target by default, so on the host cargo needs `-p nativane --no-default-features --features "headless inspect"` for it. `core` runs it like this on the host, and type-checks it with all features for macOS and Windows together with `nativane-core`, `nativane-headless`, `nativane-inspect` and `nativane-cli`; `gtk` and `web` run its examples with the real backends.

`scripts/c-tests.sh headless` builds the library of `nativane-ffi`, compiles the programs in `crates/nativane-ffi/tests/c` as C11 and runs them; `core` does this on the host, and `gtk` in the container, there also with AddressSanitizer. The library for them has the feature `test-support`, with which a program can act as the user. `every.c` and `misuse.c` go through the generated list `every.h`, so a new kind, property or enum value needs no test in C; a new event needs a line in `action_for`, and a function that is not of one kind a call in both. Programs in `gtk/`, `win32/` and `appkit/` are only for that backend, and test the functions of its header, such as `nativane_gtk.h`. What the programs need of POSIX is in `windows/` for MSVC. On the host cargo needs `-p nativane-ffi --no-default-features --features headless`.

A binding of another language is in `bindings/<language>/`, and the generators of its files are in `nativane-bindgen`. `scripts/binding-tests.sh <language> headless|gtk|win32|appkit` runs all that it has: its own tests, its examples, operated by the test of the Rust examples, and the suite for bindings with its program. `core` does this on the host, `gtk` in the container, the job `windows-bindings` on Windows, and `macos` on a Mac, without a screen and with one. A new kind, property or value needs no test there.

- **C++:** `scripts/binding-tests.sh cpp gtk address` runs it with AddressSanitizer, as `gtk` does too. `tests/types.cpp` says what must not compile, and `tests/behaviour.cpp` who owns what and where errors go.
- **Python:** `core` runs it with several versions of Python, and also checks the look and the types of the files, for which uv installs the tools once; `gtk` uses the Python of the container. `tests/types_rejected.py` says what the type checkers must refuse. `mypy --platform win32` and `--platform darwin` look at what is only for Windows and macOS. With `NATIVANE_LIBRARY=$PWD/target/bindings/python/headless/libnativane_ffi.so PYTHONPATH=bindings/python/src`, one test runs with `uv run --no-project --python 3.14 python bindings/python/tests/test_signals.py`.
- **Go:** `scripts/binding-tests.sh go headless|gtk [race]` can run it with the race detector, as `gtk` does. `testdata/wrong/wrong.go` says what must not compile, and `behaviour_test.go` who owns what and where errors go.

The conformance suite, `nativane-conformance`, runs in all parts with the backend of each; section 9 of the architecture document says how to add a scenario. Without a screen, `cargo test -p nativane-conformance --no-default-features --features headless` runs it in a second, and `-- <name>` runs one scenario. A new entry of the API spec fails the suite until a scenario covers it.

CI minutes are scarce. The local run of `scripts/check.sh` is the gate for every ticket; CI runs only on request, at milestones and for changes that behave differently on another platform. See `.github/workflows/check.yml`. Its input `part` runs one job alone.

The job `windows` runs the tests of the portable crates on Windows, and those of `nativane-win32`, the conformance suite and the examples with real windows, where nothing else does: `gh workflow run check.yml --ref <branch> -f part=windows`. `core` only type-checks them for it, so look at `nativane-win32` with `cargo clippy -p nativane-win32 --all-targets --target x86_64-pc-windows-msvc`, and in the same way at `nativane-ffi`. The runner has a desktop of 1024 by 768 pixels, real keyboard and mouse input and windows that come to the front; it can also be given another resolution, scale or dark mode. A test that Windows cannot have is left out with a reason in the code. The job `windows-bindings` next to it runs `scripts/c-tests.sh` and `scripts/binding-tests.sh` in Git Bash, with `headless` and with `win32`, and `scripts/windows/reference-setup.ps1`, the steps of the skill for Windows; `-f part=windows` runs both jobs, `windows-backend` and `windows-bindings` one of them. The tests in `crates/nativane-win32/tests/composition` type with the input methods for Chinese and Korean, and leave the one that was on before. `scripts/windows/other-user.ps1` shows there that another user cannot reach an application. Some tests of `nativane-inspect` and `nativane-cli` need an administrator and pass at once without one.

The job `macos` runs `scripts/check.sh macos`, which does the same with `nativane-appkit`, on two versions of macOS, whose controls differ in look and size: `-f part=macos`. That part works on any Mac, goes on after a failure and names all of them, and in CI runs the tests of the crate with and without the setting "Keyboard navigation", elsewhere with that of the user. It also runs `scripts/c-tests.sh` and `scripts/binding-tests.sh` with `appkit` and `headless`, those of the four languages at the same time, or two and two on a Mac with few processors, and follows the steps of the skill with `scripts/reference-setup.sh`. For these it needs CMake, Go and uv, which fetches a Python 3.14 if there is none (`UV_PYTHON_DOWNLOADS=never` forbids that). The scripts have to work with the Bash of macOS, version 3.2; `scripts/macos/commands.sh` has what it and macOS lack. Look at the crate with `cargo clippy -p nativane-appkit --all-targets --target aarch64-apple-darwin`, and in the same way at `nativane-ffi`. Its tests run on the main thread, one after the other, with a harness of their own: add a test to the list `tests!` of its module. They send events within the process and keep their windows in the background, so they can run on a Mac that somebody works on. Those that would disturb are left out unless `CI` is set, or `NATIVANE_TEST_VIRTUAL_SCREEN` for the one that adds a virtual screen with two pixels for a point: those that bring an application to the front, use the clipboard or need a permission of macOS, and the program `tests/composition`, which types with the input methods for Chinese, Japanese and Korean and leaves the one that was on before.

The format of the inspection protocol has snapshots and a published schema. After an intended change, run `INSTA_UPDATE=always UPDATE_SCHEMA=1 cargo test -p nativane-inspect` and read the difference.

Keep the test suites quick. No test may sleep for a fixed time; wait for a condition with a timeout.

## Tickets and branches

Tickets live in `.rohrpost/`. The orchestrating session is the only one that changes them. Work happens on one branch per ticket, in its own worktree under `.worktrees/`. Commit messages say what changed and why.
