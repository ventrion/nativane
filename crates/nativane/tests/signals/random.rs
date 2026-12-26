//! Random graphs with random changes, against a direct calculation.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane::untyped::Application;
use nativane::{Signal, State};
use proptest::prelude::*;

use crate::Harness;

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

/// Has an effect on the signal `from` set a source to what it saw. The source
/// is one that `from` does not depend on, directly or through other writers, so
/// every chain of writers ends.
#[derive(Clone, Debug)]
struct Writer {
    from: usize,
    target: usize,
}

fn writer() -> impl Strategy<Value = Writer> {
    (any::<usize>(), any::<usize>()).prop_map(|(from, target)| Writer { from, target })
}

/// The lowest and highest source each signal depends on, itself included.
fn source_ranges(sources: usize, rules: &[Rule]) -> Vec<(usize, usize)> {
    let mut ranges: Vec<_> = (0..sources).map(|at| (at, at)).collect();
    for rule in rules {
        let a = ranges[rule.left % ranges.len()];
        let b = rule.right.map_or(a, |right| ranges[right % ranges.len()]);
        ranges.push((a.0.min(b.0), a.1.max(b.1)));
    }
    ranges
}

/// The inputs a callback had when it last ran, and how often it ran with the
/// same ones again.
#[derive(Default)]
struct Calls {
    last: Cell<Option<(u32, u32)>>,
    count: Cell<u32>,
    repeats: Cell<u32>,
}

impl Calls {
    fn record(&self, inputs: (u32, u32)) {
        self.count.set(self.count.get() + 1);
        if self.last.replace(Some(inputs)) == Some(inputs) {
            self.repeats.set(self.repeats.get() + 1);
        }
    }

    fn start_batch(&self) {
        self.count.set(0);
        self.repeats.set(0);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn effects_see_what_a_direct_calculation_gives(
        sources in proptest::collection::vec(0..8u32, 1..5),
        rules in proptest::collection::vec(rule(), 0..20),
        watched in proptest::collection::vec(any::<usize>(), 1..8),
        writers in proptest::collection::vec(writer(), 0..4),
        batches in proptest::collection::vec(proptest::collection::vec(set(), 0..5), 1..8),
    ) {
        let harness = Harness::new();
        let states: Vec<State<u32>> = sources
            .iter()
            .map(|&value| harness.ui.state(value))
            .collect();
        let mut signals: Vec<Signal<u32>> = states.iter().map(|s| (**s).clone()).collect();
        let computed: Rc<[Rc<Calls>]> = rules.iter().map(|_| Rc::default()).collect();
        for (rule, calls) in rules.iter().zip(&*computed) {
            let (rule, calls) = (rule.clone(), Rc::clone(calls));
            let left = signals[rule.left % signals.len()].clone();
            let next = match rule.right {
                Some(right) => {
                    let right = &signals[right % signals.len()];
                    left.combine(right, move |a, b| {
                        calls.record((*a, *b));
                        rule.apply(*a, *b)
                    })
                }
                None => left.map(move |a| {
                    calls.record((*a, 0));
                    rule.apply(*a, 0)
                }),
            };
            signals.push(next);
        }
        let seen: Vec<Rc<RefCell<Vec<u32>>>> = watched.iter().map(|_| Rc::default()).collect();
        for (&at, seen) in watched.iter().zip(&seen) {
            let seen = Rc::clone(seen);
            let (signal, computed) = (signals[at % signals.len()].clone(), Rc::clone(&computed));
            let count = move || computed.iter().map(|calls| calls.count.get()).sum::<u32>();
            let id = signal.signal_id().unwrap();
            let effect = move |_: &Application| {
                let before = count();
                seen.borrow_mut().push(signal.get());
                assert_eq!(count(), before, "it was not up to date");
            };
            let window = harness.window.node_id().unwrap();
            harness.app.create_effect(window, &[id], effect).unwrap();
        }
        let ranges = source_ranges(sources.len(), &rules);
        // The highest source that can reach each source through writers.
        let mut highest: Vec<usize> = (0..sources.len()).collect();
        let wrote: Rc<Calls> = Rc::default();
        let writes = Rc::new(Cell::new(0));
        for writer in &writers {
            let from = writer.from % signals.len();
            let (low, high) = ranges[from];
            // Sources up to `high` may feed `from`, so write only above.
            let above = sources.len() - 1 - high;
            if above == 0 || highest[low..=high].iter().any(|&h| h > high) {
                continue;
            }
            let target = high + 1 + writer.target % above;
            highest[target] = highest[target].max(high);
            let (state, writes, wrote) = (states[target].clone(), Rc::clone(&writes), Rc::clone(&wrote));
            let own = Rc::new(Calls::default());
            harness.effect(&signals[from], move |value| {
                own.record((value, 0));
                wrote.repeats.set(wrote.repeats.get() + own.repeats.take());
                writes.set(writes.get() + 1);
                state.set(value);
            });
        }
        harness.turn();

        for batch in batches {
            computed.iter().for_each(|calls| calls.start_batch());
            wrote.start_batch();
            writes.set(0);
            let ran: Vec<usize> = seen.iter().map(|seen| seen.borrow().len()).collect();
            // A read between two changes may compute a signal once for each.
            let mut reads = 0;
            // Without reads, writes and a second change of a source, nothing
            // can go back to an earlier value within the batch.
            let mut touched = vec![false; sources.len()];
            let mut is_plain = true;
            for set in batch {
                let source = set.source % sources.len();
                is_plain &= !std::mem::replace(&mut touched[source], true);
                states[source].set(set.value);
                if let Some(read) = set.read {
                    let read = read % signals.len();
                    let now: Vec<u32> = states.iter().map(|state| state.get()).collect();
                    prop_assert_eq!(signals[read].get(), calculate(&now, &rules)[read]);
                    reads += 1;
                    is_plain = false;
                }
            }
            harness.turn();

            let now: Vec<u32> = states.iter().map(|state| state.get()).collect();
            let expected = calculate(&now, &rules);
            let writes = writes.get();
            is_plain &= writes == 0;
            for calls in &*computed {
                let count = calls.count.get();
                prop_assert!(count <= 1 + reads + writes, "computed {} times", count);
                if is_plain {
                    prop_assert_eq!(calls.repeats.get(), 0, "computed without new input");
                }
            }
            for ((&at, seen), ran) in watched.iter().zip(&seen).zip(ran) {
                let seen = seen.borrow();
                prop_assert_eq!(seen.last(), Some(&expected[at % signals.len()]));
                prop_assert!(seen.len() <= ran + 1 + writes as usize);
                if is_plain && ran > 0 && seen.len() > ran {
                    prop_assert_ne!(seen[ran], seen[ran - 1], "ran without new input");
                }
            }
            if is_plain {
                prop_assert_eq!(wrote.repeats.get(), 0, "a writer ran without new input");
            }
        }
    }
}
