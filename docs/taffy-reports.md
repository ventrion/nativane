# Reports for Taffy

Differences from CSS that the layout comparison found in Taffy 0.17.0. The core works around all three in `crates/nativane-core/src/layout/`. The issues hold the examples and the explanations.

A workaround can go when the Taffy version in `Cargo.toml` has the fix, and the trees named below, in `crates/nativane-web/tests/browser/compare.spec.js`, and the random ones pass without it.

| Taffy | Difference | Workaround | Tree |
|---|---|---|---|
| [#1543](https://github.com/DioxusLabs/taffy/issues/1543), sent by us | An item whose used flex factor is zero is not frozen if its other factor is not zero. | `freeze` and `thaw` in `boxes.rs` | "an item that cannot grow keeps its min_width before space is shared" |
| [#1524](https://github.com/DioxusLabs/taffy/issues/1524), known before; fix proposed in [#1525](https://github.com/DioxusLabs/taffy/pull/1525) | An item with an explicit min or max size below its padding shrinks below the padding. | the limits in `floor_at_padding` in `style.rs` | "a box does not shrink below its padding" |
| [#1544](https://github.com/DioxusLabs/taffy/issues/1544), sent by us | A total violation that is zero but for rounding freezes only some of the items. | `off_the_tie` in `boxes.rs` | "at its smallest width a Row holds every item at its limit" |

The two trees with a `max_*` below a `min_*` check that `freeze` does not take out too many items. They have to pass without it too.
