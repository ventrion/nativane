# Releasing

All packages have one version, and are published together by [release.yml](../.github/workflows/release.yml) when a tag such as `v0.1.0` is pushed.

| What | Where | How the workflow may do it |
|---|---|---|
| The crates `nativane`, `nativane-core`, `-headless`, `-inspect`, `-gtk`, `-web`, `-win32`, `-appkit` and `-cli` | crates.io | the secret `CARGO_REGISTRY_TOKEN` of the environment `release`, or trusted publishing where there is none |
| The wheels, with the library in them | PyPI, `nativane` | trusted publishing: repository `ventrion/nativane`, workflow `release.yml`, environment `release` |
| The library with its headers, for C, C++ and Go | the release on GitHub | the token of the workflow |
| The Go module | the tag `bindings/go/v0.1.0`, which the workflow makes | the token of the workflow |
| `nativane mcp` | the MCP Registry, `io.github.ventrion/nativane`, from [server.json](../crates/nativane-cli/server.json) | the identity of the workflow |
| The formula of the command | `ventrion/homebrew-nativane` | by hand, after the release |

## Steps

1. `cargo xtask version 0.2.0`, then `cargo xtask gen`, and write `docs/releases/0.2.0.md`. With the change of the version comes that of `Cargo.lock`.
2. Put the label `run-release` on the pull request. It does all but the publishing: each crate is built from its package alone, and applications in C++, Go and Python are started and operated with the archives and the wheels, on machines that did not build them.
3. After the merge, tag the commit on `main`: `git tag v0.2.0 && git push origin v0.2.0`.
4. The owner approves the environment `release` in the run. Nothing is published before that. The job `try-arm-mac` holds nothing up, as GitHub often has no such Mac. Without it, put the files of the artifact `library-macos` into `target/dist` on one and run `scripts/release/library.sh test`.
5. Put the new version into the formula of the tap, with the SHA-256 of the crate `nativane-cli`.

A run can be repeated after a failure (`gh run rerun --failed`): what is published already is left out. A published version cannot be replaced. If one is broken, yank it on crates.io and PyPI, and publish the next.

## What is decided

- **0.x is an alpha.** The number stays plain, as `0.1.0-alpha.1` is another text on PyPI than on crates.io, and is not installed unless one asks for it. The READMEs, the classifier on PyPI and the mark "pre-release" on GitHub say it. The crates want each other in exactly their own version, as only `nativane` has an API for others.
- **The library is built on Ubuntu 24.04**, the oldest system with GTK 4.14, so it needs glibc 2.39. The tag of the wheel says that; GTK itself is not in the wheel, as an application has to use the one of the desktop.
- **`nativane-ffi` is not on crates.io.** It is a library for C, and who wants that takes the archive.
- **Not yet:** vcpkg wants six months of public development or a release that old, so not before the end of June 2027. Conan has no recipe yet. The collection of Homebrew itself wants 225 stars for a project of one's own, so the tap is ours.
