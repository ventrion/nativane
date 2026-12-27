//! The numbers that stand for applications, and for what belongs to one.
//!
//! A handle says which application it belongs to. So a function needs no other
//! argument to find it, and one of another application or thread is noticed
//! before anything is looked up. From the lowest bit: 22 bits for the slot, 22
//! for its generation, 2 for what it is, 18 for the number of the application.
//!
//! Slot and generation of an application are zero. The value of a bound property
//! has the same type and a count there, which is never zero.

use nativane_core::{EffectId, NodeId, SignalId};

use crate::error::{Failure, Outcome};
use crate::generated::status;

const PART: u32 = NodeId::PART_BITS;
const PART_MASK: u64 = (1 << PART) - 1;
const TYPE: u32 = 2 * PART;
const APPLICATION: u32 = TYPE + 2;
/// The highest number of an application. A number is not used again.
pub(crate) const MAX_APPLICATION: u32 = (1 << (u64::BITS - APPLICATION)) - 1;
/// The highest count of a value.
pub(crate) const MAX_VALUE: u64 = (1 << TYPE) - 1;

const OF_APPLICATION: u64 = 0;
const OF_NODE: u64 = 1;
const OF_SIGNAL: u64 = 2;
const OF_EFFECT: u64 = 3;

pub(crate) fn from_application(application: u32) -> u64 {
    u64::from(application) << APPLICATION | OF_APPLICATION << TYPE
}

/// For the value with this count, from 1 to `MAX_VALUE`.
pub(crate) fn from_value(application: u32, count: u64) -> u64 {
    from_application(application) | count
}

pub(crate) fn from_node(application: u32, node: NodeId) -> u64 {
    from_slot(application, OF_NODE, node)
}

pub(crate) fn from_signal(application: u32, signal: SignalId) -> Outcome<u64> {
    slot(signal.to_u64().get()).map(|slot| from_slot(application, OF_SIGNAL, slot))
}

pub(crate) fn from_effect(application: u32, effect: EffectId) -> Outcome<u64> {
    slot(effect.to_u64().get()).map(|slot| from_slot(application, OF_EFFECT, slot))
}

/// Signals and effects have the same numbers in the core as nodes.
fn slot(raw: u64) -> Outcome<NodeId> {
    NodeId::from_u64(raw).ok_or_else(|| Failure::new(status::INTERNAL, "not a slot"))
}

fn from_slot(application: u32, of: u64, slot: NodeId) -> u64 {
    u64::from(application) << APPLICATION
        | of << TYPE
        | u64::from(slot.generation()) << PART
        | u64::from(slot.index())
}

/// The number of the application that a handle stands for.
pub(crate) fn to_application(handle: u64) -> Outcome<u32> {
    let (application, of, rest) = split(handle)?;
    match (of, rest) {
        (OF_APPLICATION, 0) => Ok(application),
        _ => Err(wrong("an application", of, rest)),
    }
}

/// The application and the node that a handle stands for.
pub(crate) fn to_node(handle: u64) -> Outcome<(u32, NodeId)> {
    to_slot(handle, OF_NODE, "a node")
}

/// The same for a signal.
pub(crate) fn to_signal(handle: u64) -> Outcome<(u32, SignalId)> {
    let (application, slot) = to_slot(handle, OF_SIGNAL, "a signal")?;
    let signal = SignalId::from_u64(slot.to_u64().get());
    Ok((application, signal.ok_or_else(never_given)?))
}

/// The same for an effect.
pub(crate) fn to_effect(handle: u64) -> Outcome<(u32, EffectId)> {
    let (application, slot) = to_slot(handle, OF_EFFECT, "an effect")?;
    let effect = EffectId::from_u64(slot.to_u64().get());
    Ok((application, effect.ok_or_else(never_given)?))
}

/// The application of the value that a handle stands for.
pub(crate) fn to_value(handle: u64) -> Outcome<u32> {
    let (application, of, rest) = split(handle)?;
    match (of, rest) {
        (OF_APPLICATION, 1..) => Ok(application),
        _ => Err(wrong("a value", of, rest)),
    }
}

fn to_slot(handle: u64, expected: u64, name: &str) -> Outcome<(u32, NodeId)> {
    let (application, of, rest) = split(handle)?;
    if of != expected {
        return Err(wrong(name, of, rest));
    }
    let slot = slot_of(rest).ok_or_else(never_given)?;
    Ok((application, slot))
}

/// `None` if the generation is 0, which no slot has.
fn slot_of(rest: u64) -> Option<NodeId> {
    let (index, generation) = (rest & PART_MASK, rest >> PART);
    // Neither is cut off, both have 22 bits.
    NodeId::new(index as u32, generation as u32)
}

/// The number of the application that a handle of any type belongs to. `None` if
/// it has the form of none.
pub(crate) fn owner(handle: u64) -> Option<u32> {
    let (application, of, rest) = split(handle).ok()?;
    let is_one = of == OF_APPLICATION || slot_of(rest).is_some();
    is_one.then_some(application)
}

/// The application, which is never 0, what the handle is for, and the rest.
fn split(handle: u64) -> Outcome<(u32, u64, u64)> {
    if handle == 0 {
        return Err(Failure::zero_handle());
    }
    // Not cut off, it has 18 bits.
    match (handle >> APPLICATION) as u32 {
        0 => Err(never_given()),
        application => {
            let rest = handle & ((1 << TYPE) - 1);
            Ok((application, handle >> TYPE & 0b11, rest))
        }
    }
}

/// For a handle that is not what the function expects.
fn wrong(expected: &str, of: u64, rest: u64) -> Failure {
    let found = match of {
        OF_APPLICATION if rest == 0 => "an application",
        OF_APPLICATION => "a value",
        _ if slot_of(rest).is_none() => return never_given(),
        OF_NODE => "a node",
        OF_SIGNAL => "a signal",
        _ => "an effect",
    };
    let message = format!("the handle is that of {found}, not of {expected}");
    Failure::new(status::HANDLE, message)
}

/// For a number that this library has not given to anyone.
pub(crate) fn never_given() -> Failure {
    Failure::new(status::HANDLE, "the number is not a handle")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handle_names_its_application_and_what_it_is_for() {
        let last = (1 << PART) - 1;
        for (application, index, generation) in [
            (1, 0, 1),
            (7, 3, 2),
            (MAX_APPLICATION, last, last),
            (1, last, 1),
            (MAX_APPLICATION, 0, last),
        ] {
            let node = NodeId::new(index, generation).unwrap();
            let signal = SignalId::from_u64(node.to_u64().get()).unwrap();
            let effect = EffectId::from_u64(node.to_u64().get()).unwrap();
            let count = node.to_u64().get() & MAX_VALUE;
            let handles = [
                from_application(application),
                from_node(application, node),
                from_signal(application, signal).unwrap(),
                from_effect(application, effect).unwrap(),
                from_value(application, count),
            ];
            for (of, handle) in handles.into_iter().enumerate() {
                assert_eq!(owner(handle), Some(application));
                let found = [
                    to_application(handle).map(|found| found == application),
                    to_node(handle).map(|found| found == (application, node)),
                    to_signal(handle).map(|found| found == (application, signal)),
                    to_effect(handle).map(|found| found == (application, effect)),
                    to_value(handle).map(|found| found == application),
                ];
                for (as_if, found) in found.into_iter().enumerate() {
                    match found {
                        Ok(is_same) => assert!(is_same && as_if == of),
                        Err(failure) => {
                            assert_eq!(failure.status, status::HANDLE);
                            assert!(failure.message.contains("not of") && as_if != of);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn no_other_number_is_a_handle() {
        // Without an application, or without a generation.
        for number in [
            0,
            1,
            MAX_VALUE,
            3 << TYPE,
            1 << APPLICATION | OF_NODE << TYPE | 1,
        ] {
            assert!(to_application(number).is_err(), "{number}");
            assert!(to_node(number).is_err(), "{number}");
            assert!(to_signal(number).is_err(), "{number}");
            assert!(to_effect(number).is_err(), "{number}");
            assert!(to_value(number).is_err(), "{number}");
            assert_eq!(owner(number), None, "{number}");
        }
    }
}
