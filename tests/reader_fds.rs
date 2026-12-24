//! Run the descriptor check in its own test process so the set is stable.

#![cfg(all(
    target_os = "linux",
    feature = "read",
    feature = "write",
    feature = "fs"
))]

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::Write;
use std::os::fd::AsRawFd;

use stipplefs::read::Image;
use stipplefs::write::{Builder, Options};

fn descriptors() -> BTreeSet<OsString> {
    std::fs::read_dir("/proc/self/fd")
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect()
}

#[test]
fn dropping_owned_readers_closes_the_image_files() {
    let bytes = Builder::new(Options::default()).unwrap().build().unwrap();
    let path = std::env::temp_dir().join(format!("stipplefs-reader-{}", std::process::id()));
    let mut file = std::fs::File::create_new(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    file.write_all(&bytes).unwrap();
    let image_path = format!("/proc/self/fd/{}", file.as_raw_fd());
    let before = descriptors();
    for _ in 0..1000 {
        let image = Image::open(&image_path).unwrap();
        let budget = image.default_budget();
        drop(image.into_reader(budget).unwrap());
    }
    let after = descriptors();
    assert!(
        before == after,
        "open descriptors before: {}, after: {}",
        before.len(),
        after.len()
    );
}
