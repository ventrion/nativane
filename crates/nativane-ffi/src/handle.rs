//! The numbers that stand for applications and nodes.
//!
//! A handle says which application it belongs to. So a function needs no other
//! argument to find it, and one of another application or thread is noticed
//! before anything is looked up. From the lowest bit: 22 bits for the slot, 22
//! for its generation, 2 for what it is, 18 for the number of the application.

use nativane_core::NodeId;

use crate::error::{Failure, Outcome};
use crate::generated::status;

const PART: u32 = NodeId::PART_BITS;
const PART_MASK: u64 = (1 << PART) - 1;
const TYPE: u32 = 2 * PART;
const APPLICATION: u32 = TYPE + 2;
/// The highest number of an application. A number is not used again.
pub(crate) const MAX_APPLICATION: u32 = (1 << (u64::BITS - APPLICATION)) - 1;

const OF_APPLICATION: u64 = 0;
const OF_NODE: u64 = 1;

pub(crate) fn from_application(application: u32) -> u64 {
    u64::from(application) << APPLICATION | OF_APPLICATION << TYPE
}

pub(crate) fn from_node(application: u32, node: NodeId) -> u64 {
    u64::from(application) << APPLICATION
        | OF_NODE << TYPE
        | u64::from(node.generation()) << PART
        | u64::from(node.index())
}

/// The number of the application that a handle stands for.
pub(crate) fn to_application(handle: u64) -> Outcome<u32> {
    let (application, of, rest) = split(handle)?;
    match (of, rest) {
        (OF_APPLICATION, 0) => Ok(application),
        (OF_APPLICATION, _) => Err(never_given()),
        _ => Err(wrong("an application", of)),
    }
}

/// The application and the node that a handle stands for.
pub(crate) fn to_node(handle: u64) -> Outcome<(u32, NodeId)> {
    let (application, of, rest) = split(handle)?;
    let (index, generation) = (rest & PART_MASK, rest >> PART);
    // Neither is cut off, both have 22 bits.
    let node = NodeId::new(index as u32, generation as u32);
    match node.filter(|_| of == OF_NODE) {
        Some(node) => Ok((application, node)),
        None if of == OF_NODE => Err(never_given()),
        None => Err(wrong("a node", of)),
    }
}

/// The number of the application that a handle of any type belongs to. `None` if
/// it has the form of none.
pub(crate) fn owner(handle: u64) -> Option<u32> {
    let of_node = || to_node(handle).map(|(application, _)| application);
    to_application(handle).or_else(|_| of_node()).ok()
}

fn split(handle: u64) -> Outcome<(u32, u64, u64)> {
    if handle == 0 {
        return Err(Failure::zero_handle());
    }
    let rest = handle & ((1 << TYPE) - 1);
    // Not cut off, it has 18 bits.
    let application = (handle >> APPLICATION) as u32;
    Ok((application, handle >> TYPE & 0b11, rest))
}

fn wrong(expected: &str, of: u64) -> Failure {
    let found = match of {
        OF_APPLICATION => "an application",
        OF_NODE => "a node",
        _ => return never_given(),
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
    fn a_handle_names_its_application_and_its_node() {
        let last = (1 << PART) - 1;
        for (application, index, generation) in [
            (1, 0, 1),
            (7, 3, 2),
            (MAX_APPLICATION, last, last),
            (1, last, 1),
            (MAX_APPLICATION, 0, last),
        ] {
            let node = NodeId::new(index, generation).unwrap();
            let handle = from_node(application, node);
            assert_eq!(to_node(handle).unwrap(), (application, node));
            assert_eq!(to_application(handle).unwrap_err().status, status::HANDLE);
            let handle = from_application(application);
            assert_eq!(to_application(handle).unwrap(), application);
            assert_eq!(to_node(handle).unwrap_err().status, status::HANDLE);
            assert_eq!(owner(handle), Some(application));
            assert_eq!(owner(from_node(application, node)), Some(application));
        }
    }

    #[test]
    fn no_other_number_is_a_handle() {
        for number in [0, 1, 1 << 60 | 1, u64::MAX, 3 << TYPE] {
            assert!(to_application(number).is_err(), "{number}");
            assert!(to_node(number).is_err(), "{number}");
            assert_eq!(owner(number), None, "{number}");
        }
    }
}
