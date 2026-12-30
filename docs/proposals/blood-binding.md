# A binding for Blood

Accepted by the owner on 2026-12-30: experimental, now, and with messages. [ADR 0034](../adr/0034-blood-binding.md) says what was built, and section 10 of [architecture.md](../architecture.md) what it does. This stays as the reason, and for the conditions at its end. Written on 2026-12-30 against Blood 0.0.28 (`blood 0.0.28 (#cfa97bf2)`) and its repository at `0c8d0b4c`. Blood changes weekly, so check the facts again before acting on them. Terms are those of [CONTEXT.md](../../CONTEXT.md).

[Blood](https://github.com/anomalyco/blood) is a compiled language with ownership, typed effects and no garbage collector, by Anomaly, who also make OpenCode. The research compiler `jkindrix/blood` is another project with the same name.

## In short

**Recommendation: not first class yet. An experimental binding is possible today, if the owner accepts another shape for it.**

- **The C ABI works from Blood as it is.** A trial called the real library without a screen: windows, properties, events, bound properties and messages from another thread. Nothing in the ABI has to change.
- **The API of the other bindings cannot be written in Blood 0.0.28.** A closure that captures cannot be kept, so `on_click(|| count.set(0))` has no equivalent. That is the heart of section 10 of the [architecture](../architecture.md#10-bindings). Blood's own rules say "[can't be kept yet](https://github.com/anomalyco/blood/blob/dev/docs/features/ownership-spec.md)" (rule 15) and describe the design that would allow it.
- **Messages work instead**, in the shape that Blood's own UI library has. The trial needed about 60 lines of Blood and a small bridge in C.
- **Blood is 0.0.x.** Ten releases came out in eight days, there is no compatibility before 1.0, and Windows is experimental. First class here means every platform and every check, which would tie our gate to that pace.

**Questions to the owner:**

1. **Now, or later?** I recommend an experimental binding on Linux and macOS with a pinned compiler, outside `scripts/check.sh`, or waiting. Both are fine; making it first class now is not.
2. **May one binding have another shape?** I recommend yes for Blood, with messages, since it is what a Blood programmer knows from `ui.app`. The alternative is to wait for closures that can be kept.

## What was tried

On Linux ARM64, in a Debian 13 container with Clang, against `libnativane_ffi.so` built with `headless inspect test-support`. All of it is trial code, not in the repository.

| Trial | Result |
|---|---|
| A closure that captures, as a handler for C | refused by the compiler: `unsupported closure` |
| A plain `fn` that calls the library, as a handler | refused: "`fn(...)` values cannot carry ambient services" |
| An exported function (`@c_fn`) with the state behind `user_data` | works; a click changes the state |
| The same, generic over the type of the state | refused: "exported functions cannot be generic" |
| Any state together with its handler in a box (`std.hot`) | refused: a box may not hold a function |
| Messages through one closure that lives as long as `run` | works, with a text from `on_change` |
| Bound properties (`fn(State) -> str`) with one signal for the whole state | works; the labels follow |
| 1,000 messages from another thread through a channel and `nva_app_post` | all arrive |
| Wrong property, misspelled name, wrong type of a value or payload | all four are refused by the compiler, with the line |
| All 921 functions of `nativane.h`, with a wrapper for each and pointers as numbers | checked in 0.8 s, after an edit in 0.3 s; first build 3.8 s |
| The binding as a package of its own, fetched with Git | works; the application must grant `allow_ffi: true` |
| Code for Windows, macOS and wasm32 (`--emit ir`) | is generated; not linked and not run |

Not tried: a backend with a real screen, Windows, macOS, a Table or List, and embedding a widget of the platform.

## The shape that works

`nva_app_run` returns only when the application ends. So one closure that captures everything can be lent to it for that time, which Blood allows. A bridge in C, as [Go has one](../adr/0015-go-binding.md), gives the library a number as `user_data` and hands each event to that closure.

```blood
enum Msg { Add, Named { name: str } }
struct State { count: u64, name: str }

ui.label().bind_text(mut ui, state, { s => "Count: ${s.count}" })
ui.button().on_click(mut ui, .Add)
ui.text_input().on_change(mut ui, { move t => Msg.Named { name: t } })

fn on(mut s: State, move m: Msg) {
    match move m {
        .Add => s.count += 1
        .Named { name } => s.name = name
    }
}
```

This is an abridged form of what ran. Compared with the other bindings:

| Section 10 asks for | In Blood |
|---|---|
| typed handles, one method for each property and event | the same, generated |
| handlers that take what they need with them | a message, and one function `on` for all |
| `state`, `map`, `combine` | one state; a property is bound to a function of it that captures nothing |
| `ui.post(function)` | a message through a channel |
| a panic in a handler goes to the error handler | a typed `fail` could; a trap, such as a division by zero, ends the process with status 101 |
| errors with the line of the call | no way found to get it; the suite has `NATIVANE_BINDING_WITHOUT_LINES=1` for that |

**One danger belongs to the bridge.** If C calls the closure while `on` is running, Blood's compiler does not notice, and the state changes under an exclusive borrow. A trial showed this. The library calls back within a call when a property is bound and when a call fails. So the bridge must refuse or put off every nested call, and that needs tests of its own.

## Why not first class now

**Pace.** Versions [0.0.19 to 0.0.28](https://github.com/anomalyco/blood/releases) appeared from 22 to 30 December 2026. The notes for 0.0.27 count 41 removed and 297 changed public signatures in `std` and `pkg`; those for 0.0.28 count 4 and 3. The notes name few changes to foreign functions, so a small binding would suffer less than those numbers suggest. `blood rewrite` helps with renames, but not on Windows.

**Safety.** The project's [security policy](https://github.com/anomalyco/blood/blob/dev/.github/SECURITY.md) says that the ownership checker "still accepts some unsafe programs".

**Windows.** There is a release for x86-64, and CI runs on it. But Blood's [targets](https://github.com/anomalyco/blood/blob/dev/docs/targets.md) call it experimental, and its [Windows guide](https://github.com/anomalyco/blood/blob/dev/docs/windows-bootstrap.md) says that the desktop applications and the proofs of the C ABI passed on an earlier compiler and were not run again. Downloading a pinned compiler does not work there either. For macOS, there is a release for Apple Silicon only, from version 15 on.

**No way to help upstream but issues.** Blood [takes no outside pull requests](https://github.com/anomalyco/blood/blob/dev/CONTRIBUTING.md). There were 3,821 open issues on 30 December.

**What first class costs here.** Go is the measure: about 3,300 lines by hand, 5,300 of tests, conformance and examples, and 700 of generators, plus its part in the skill, the reference, the website, three platforms in CI, and every new kind since. Blood adds Clang to what the checks need.

## Why it is still worth watching

**Attention is real, use is unproven.** The repository has 27,900 stars, 18 days after it was created, but 15 contributors. Projects outside exist, among them an office suite and curated lists. The stars show interest in the launch, not how many people build with it.

**There is a gap that Nativane fills.** Blood's [`pkg/ui`](https://github.com/anomalyco/blood/tree/dev/pkg/ui) draws its controls itself on the GPU, with support for screen readers. A search of the titles of Blood's issues found none about GTK or native controls. A binding would offer what `pkg/ui` does not: the controls of the platform.

**It suits agents**, one of our aims: mistakes are refused with a line and mostly a hint, and a check takes under a second.

## If the answer is "experimental"

1. A generator `nativane_bindgen::blood`, and the bridge in C with its guard against nested calls.
2. `run`, messages, bound properties, errors, and messages from other threads.
3. The examples `counter` and `form`, and `every` of the conformance suite, on Linux without a screen and with GTK.
4. A README that says "experimental", names the one supported version of Blood, and leaves out Windows.

It stays out of `scripts/check.sh`, the skill and the list of supported languages, so that a new Blood never blocks a ticket.

## When to look again

First class makes sense when all of these are true:

- Closures that capture can be kept, or the owner has accepted messages. [Issue 12685](https://github.com/anomalyco/blood/issues/12685) asks for the first.
- The binding has gone through several releases of Blood without a change by hand.
- Blood tests its C ABI on Windows again and no longer calls the platform experimental.
- Somebody outside has asked for it, or uses the experimental binding.
