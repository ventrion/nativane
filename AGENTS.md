# Working on Veyra

Read before changing code: [CONTEXT.md](CONTEXT.md) for the terms, [docs/architecture.md](docs/architecture.md) for the contracts, [docs/adr/](docs/adr/) for the reasons.

## Rules

- The architecture document is the source of truth for behaviour, `spec/veyra.toml` for the API. A change to either is made on purpose, in the same change as the code, and named in the hand-back. Do not invent platform-specific behaviour.
- `veyra-core` has no OS, GUI or browser dependency and builds for `wasm32-unknown-unknown`.
- Never edit generated files. Change the spec or the generator and run `cargo xtask gen`.
- Use the terms from CONTEXT.md in code, documentation and messages, not the ones listed under _Avoid_.
- Invalid use of the API returns an error. Library code does not panic, and does not use `unwrap` or `expect` outside tests except where a comment proves it cannot fail.
- `unsafe` needs a `// SAFETY:` comment and belongs in `veyra-ffi` or a backend.
- Prefer an established library to hand-written parsing, layout or encoding.
- A new dependency needs a reason in the hand-back. Its licence must be permissive.
- Test behaviour through the public interface. Every bug fix starts with a failing test.

## Checks

`scripts/check.sh` runs everything. `scripts/check.sh <part>` runs one part: `core`, `gtk` or `web`. GTK builds and tests run in the container that the script starts, because GTK4 is not expected on the host.

Keep the test suites quick. No test may sleep for a fixed time; wait for a condition with a timeout.

## Tickets and branches

Tickets live in `.rohrpost/`. The orchestrating session is the only one that changes them. Work happens on one branch per ticket, in its own worktree under `.worktrees/`. Commit messages say what changed and why.
