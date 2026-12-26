//! Random graphs with random changes, against a direct calculation.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use proptest::prelude::*;
use veyra::{Signal, State};

use crate::recording::Harness;

/// A derived signal over one or two earlier ones, chosen modulo their number.
/// A small `modulus` makes unchanged values likely.
#[derive(Clone, Debug)]
struct Rule {
    left: usize,
    right: Option<usize>,
    modulus: u32,
}

impl Rule {
    fn apply(&self, a: u32, b: u32) -> u32 {
        (a.wrapping_mul(3).wrapping_add(b)) % self.modulus
    }
}

#[derive(Clone, Debug)]
struct Set {
    source: usize,
    value: u32,
    /// Reads this signal right after.
    read: Option<usize>,
}

fn rule() -> impl Strategy<Value = Rule> {
    let right = proptest::option::of(any::<usize>());
    (any::<usize>(), right, 1..20u32).prop_map(|(left, right, modulus)| Rule {
        left,
        right,
        modulus,
    })
}

fn set() -> impl Strategy<Value = Set> {
    let read = proptest::option::of(any::<usize>());
    (any::<usize>(), 0..8u32, read).prop_map(|(source, value, read)| Set {
        source,
        value,
        read,
    })
}

fn calculate(sources: &[u32], rules: &[Rule]) -> Vec<u32> {
    let mut values = sources.to_vec();
    for rule in rules {
        let a = values[rule.left % values.len()];
        let b = rule.right.map_or(0, |right| values[right % values.len()]);
        values.push(rule.apply(a, b));
    }
    values
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn bindings_see_what_a_direct_calculation_gives(
        sources in proptest::collection::vec(0..8u32, 1..5),
        rules in proptest::collection::vec(rule(), 0..20),
        bound in proptest::collection::vec(any::<usize>(), 1..8),
        batches in proptest::collection::vec(proptest::collection::vec(set(), 0..5), 1..8),
    ) {
        let harness = Harness::new();
        let (app, (window, _)) = (&harness.app, harness.window());
        let states: Vec<State<u32>> = sources
            .iter()
            .map(|&value| State::new(app, value).unwrap())
            .collect();
        let mut signals: Vec<Signal<u32>> = states.iter().map(|s| (**s).clone()).collect();
        let runs: Vec<Rc<Cell<u32>>> = rules.iter().map(|_| Rc::default()).collect();
        for (rule, runs) in rules.iter().zip(&runs) {
            let (rule, runs) = (rule.clone(), Rc::clone(runs));
            let left = signals[rule.left % signals.len()].clone();
            let next = match rule.right {
                Some(right) => {
                    let right = &signals[right % signals.len()];
                    left.combine(right, move |a, b| {
                        runs.set(runs.get() + 1);
                        rule.apply(*a, *b)
                    })
                }
                None => left.map(move |a| {
                    runs.set(runs.get() + 1);
                    rule.apply(*a, 0)
                }),
            };
            signals.push(next.unwrap());
        }
        let seen: Vec<Rc<RefCell<Vec<u32>>>> = bound.iter().map(|_| Rc::default()).collect();
        for (&at, seen) in bound.iter().zip(&seen) {
            let seen = Rc::clone(seen);
            signals[at % signals.len()]
                .bind(window, move |_, value| seen.borrow_mut().push(*value))
                .unwrap();
        }
        harness.turn();

        let mut values = sources.clone();
        for batch in batches {
            runs.iter().for_each(|runs| runs.set(0));
            let ran: Vec<usize> = seen.iter().map(|seen| seen.borrow().len()).collect();
            // A read between two changes may compute a signal once for each.
            let mut reads = 0;
            for set in batch {
                let source = set.source % values.len();
                values[source] = set.value;
                states[source].set(set.value).unwrap();
                if let Some(read) = set.read {
                    let read = read % signals.len();
                    prop_assert_eq!(signals[read].get(), calculate(&values, &rules)[read]);
                    reads += 1;
                }
            }
            harness.turn();

            let expected = calculate(&values, &rules);
            for runs in &runs {
                prop_assert!(runs.get() <= 1 + reads, "computed {} times", runs.get());
            }
            for ((&at, seen), ran) in bound.iter().zip(&seen).zip(ran) {
                let seen = seen.borrow();
                prop_assert_eq!(seen.last(), Some(&expected[at % signals.len()]));
                prop_assert!(seen.len() <= ran + 1);
            }
        }
    }
}
