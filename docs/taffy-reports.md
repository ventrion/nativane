# Reports for Taffy

Differences from CSS that the layout comparison found in Taffy 0.17.0. Nothing has been sent yet. The core works around all three (`crates/nativane-core/src/layout/`); each workaround can go when Taffy has the fix.

Each example is a whole `src/main.rs`, which prints what Taffy does, with this dependency:

```toml
taffy = { version = "=0.17.0", default-features = false, features = ["std", "flexbox", "taffy_tree"] }
```

## 1. An item with a zero flex factor is not frozen if its other factor is not zero

CSS Flexbox 9.7, step 2, freezes every item whose *used* flex factor (grow if the line grows, shrink if it shrinks) is zero. `resolve_flexible_lengths` in `compute/flexbox.rs` freezes only items with `flex_grow == 0.0 && flex_shrink == 0.0`. Such an item then enters the initial free space with its flex base size instead of its hypothetical size, which shows once the factors add up to less than 1.

```rust
use taffy::prelude::*;

/// x and width of the items of a row.
fn row(width: f32, items: &[Style]) -> Vec<(f32, f32)> {
    let mut tree: TaffyTree<()> = TaffyTree::new();
    tree.disable_rounding();
    let items: Vec<_> = items.iter().map(|s| tree.new_leaf(s.clone()).unwrap()).collect();
    let style = Style {
        display: Display::Flex,
        size: Size { width: length(width), height: length(10.0) },
        ..Default::default()
    };
    let root = tree.new_with_children(style, &items).unwrap();
    tree.compute_layout(root, Size::MAX_CONTENT).unwrap();
    items.iter().map(|&item| {
        let layout = tree.layout(item).unwrap();
        (layout.location.x, layout.size.width)
    }).collect()
}

fn item(basis: f32, grow: f32, shrink: f32) -> Style {
    Style { flex_basis: length(basis), flex_grow: grow, flex_shrink: shrink, ..Default::default() }
}

fn main() {
    let mut a = item(32.0, 0.0, 1.0);
    a.min_size.width = length(50.0);
    println!("{:?}", row(200.0, &[a, item(32.0, 0.25, 1.0)]));
}
```

- Expected (Chromium): `[(0, 50), (50, 61.5)]`. 118 px are free, a quarter of them go to the second item.
- Actual: `[(0.0, 50.0), (50.0, 66.0)]`. A quarter of 136 px.

The same happens with `flex_shrink: 0` and a `max_size` below the flex base size.

## 2. An explicit min size below padding and border lets an item shrink below them

The content box cannot be negative, so the used main size is at least padding plus border (CSS Flexbox 9.7, step 4d: "floor its content-box size at zero"). Step d clamps to the minimum size and then to `0.0`, not to padding plus border. The item is drawn with its padding, but its neighbours are placed as if it were narrower. With an automatic minimum size this does not happen.

```rust
use taffy::prelude::*;

/// x and width of the items of a row.
fn row(width: f32, justify: JustifyContent, items: &[Style]) -> Vec<(f32, f32)> {
    let mut tree: TaffyTree<()> = TaffyTree::new();
    tree.disable_rounding();
    let items: Vec<_> = items.iter().map(|s| tree.new_leaf(s.clone()).unwrap()).collect();
    let style = Style {
        display: Display::Flex,
        size: Size { width: length(width), height: length(10.0) },
        justify_content: justify,
        ..Default::default()
    };
    let root = tree.new_with_children(style, &items).unwrap();
    tree.compute_layout(root, Size::MAX_CONTENT).unwrap();
    items.iter().map(|&item| {
        let layout = tree.layout(item).unwrap();
        (layout.location.x, layout.size.width)
    }).collect()
}

fn item(basis: f32, grow: f32, shrink: f32) -> Style {
    Style { flex_basis: length(basis), flex_grow: grow, flex_shrink: shrink, ..Default::default() }
}

fn main() {
    let a = item(32.0, 0.0, 0.0);
    let mut b = item(26.0, 0.0, 1.0);
    b.min_size.width = length(0.0);
    b.padding.left = length(10.0);
    println!("{:?}", row(40.0, JustifyContent::FLEX_END, &[a, b]));
}
```

- Expected (Chromium): `[(-2, 32), (30, 10)]`.
- Actual: `[(0.0, 32.0), (32.0, 10.0)]`. The free space is computed with a width of 8 for the second item.

## 3. A total violation that is zero but for rounding picks a side

Step 4e freezes all items if the total violation is zero, else those with min or with max violations. The sum is compared with exactly `0.0` in `f32`. Where the clamped sizes fill the line exactly, which is the normal case at the min-content width of a row, rounding decides, and with factors below 1 the choice changes the sizes.

```rust
use taffy::prelude::*;

/// x and width of the items of a row.
fn row(width: f32, items: &[Style]) -> Vec<(f32, f32)> {
    let mut tree: TaffyTree<()> = TaffyTree::new();
    tree.disable_rounding();
    let items: Vec<_> = items.iter().map(|s| tree.new_leaf(s.clone()).unwrap()).collect();
    let style = Style {
        display: Display::Flex,
        size: Size { width: length(width), height: length(10.0) },
        ..Default::default()
    };
    let root = tree.new_with_children(style, &items).unwrap();
    tree.compute_layout(root, Size::MAX_CONTENT).unwrap();
    items.iter().map(|&item| {
        let layout = tree.layout(item).unwrap();
        (layout.location.x, layout.size.width)
    }).collect()
}

fn item(basis: f32, grow: f32, shrink: f32) -> Style {
    Style { flex_basis: length(basis), flex_grow: grow, flex_shrink: shrink, ..Default::default() }
}

fn main() {
    let mut a = item(168.0, 0.0, 0.7);
    a.min_size.width = length(72.0);
    let mut b = item(16.0, 0.0, 1.0);
    b.min_size.width = length(0.0);
    b.max_size.width = length(0.0);
    println!("{:?}", row(72.0, &[a, b]));
}
```

- Expected (Chromium): `[(0, 72), (72, 0)]`.
- Actual: `[(0.0, 89.6), (89.6, 0.0)]`.

A tolerance on the comparisons of step 4e, and on the single violations, would fix it.
