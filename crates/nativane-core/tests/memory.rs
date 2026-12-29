//! What happens where there is no memory for a picture. In a process of its own, as it
//! limits the memory of its process: here with `prlimit` of util-linux.

#![cfg(target_os = "linux")]

use std::process::Command;

use nativane_core::{Bytes, ImageFile};

const SIDE: u16 = 5_000;

/// The header of a JPEG that lies on its side, which is all that turning needs.
fn turned_jpeg() -> Vec<u8> {
    let exif =
        b"\xff\xd8\xff\xe1\x00\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
    let [high, low] = SIDE.to_be_bytes();
    let frame = [
        0xff, 0xc0, 0, 11, 8, high, low, high, low, 1, 1, 0x11, 0, 0xff, 0xda,
    ];
    [&exif[..], &frame].concat()
}

#[test]
fn turning_a_picture_without_memory_for_it_gives_nothing() {
    let header = ImageFile::read(&Bytes::from(turned_jpeg())).unwrap();
    assert!(header.is_turned());
    let row = usize::from(SIDE) * 4;
    // 100 MB, which are not touched before they are read.
    let pixels = vec![0; row * usize::from(SIDE)];
    // There is nothing wrong with them.
    assert!(header.turn::<4>(&pixels, row).is_some());

    // Room for half of it beside what the process takes already.
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find_map(|line| line.strip_prefix("VmSize:"));
    let kilobytes = line.unwrap().trim().trim_end_matches(" kB");
    let limit = kilobytes.parse::<usize>().unwrap() * 1024 + pixels.len() / 2;
    let status = Command::new("prlimit")
        .arg(format!("--pid={}", std::process::id()))
        .arg(format!("--as={limit}:"))
        .status()
        .unwrap();
    assert!(status.success());
    assert!(header.turn::<4>(&pixels, row).is_none());
}
