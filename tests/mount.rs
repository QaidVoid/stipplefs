//! Mount tests need /dev/fuse and fusermount3. Set STIPPLEFS_REQUIRE_FUSE=1
//! to require both even on a machine without FUSE.

#![cfg(all(feature = "mount", feature = "cli", feature = "write"))]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::time::{Duration, Instant};

const MK: &str = env!("CARGO_BIN_EXE_mkstipple");
const ST: &str = env!("CARGO_BIN_EXE_stipple");
const LIMIT: Duration = Duration::from_secs(10);

fn have(tool: &str) -> bool {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .any(|dir| dir.join(tool).is_file())
}

fn wait(child: &mut Child, limit: Duration) -> Option<ExitStatus> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return Some(status);
        }
        if start.elapsed() >= limit {
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn stop(child: &mut Child) -> ExitStatus {
    let _ = child.kill();
    wait(child, LIMIT).expect("child did not exit after kill")
}

fn run(cmd: &mut Command) -> Output {
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{cmd:?}: {e}"));
    if wait(&mut child, LIMIT).is_none() {
        stop(&mut child);
        panic!("{cmd:?} timed out");
    }
    child.wait_with_output().unwrap()
}

struct Scratch(PathBuf);

impl Scratch {
    fn join(&self, path: impl AsRef<Path>) -> PathBuf {
        self.0.join(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(tag: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!("stipplefs-mount-{tag}-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    Scratch(dir)
}

fn prerequisites(available: bool, required: bool) -> bool {
    if !available {
        assert!(!required, "required /dev/fuse or fusermount3 is missing");
        eprintln!("skipping mount test because /dev/fuse or fusermount3 is missing");
    }
    available
}

fn prepare(tag: &str) -> Option<Scratch> {
    prerequisites(
        Path::new("/dev/fuse").try_exists().unwrap() && have("fusermount3"),
        std::env::var_os("STIPPLEFS_REQUIRE_FUSE").as_deref() == Some("1".as_ref()),
    )
    .then(|| scratch(tag))
}

#[test]
#[should_panic(expected = "required /dev/fuse or fusermount3 is missing")]
fn required_fuse_cannot_be_skipped() {
    prerequisites(false, true);
}

struct Mounted {
    child: Child,
    point: PathBuf,
    log: PathBuf,
}

impl Mounted {
    fn wait_for_idle(&self) {
        let stat = format!("/proc/{}/stat", self.child.id());
        let started = Instant::now();
        let mut since = started;
        let mut last = None;
        loop {
            assert!(
                started.elapsed() < LIMIT,
                "mount stayed busy: {}",
                self.output()
            );
            let data = std::fs::read_to_string(&stat).unwrap();
            // The command in parentheses may contain spaces. Fields 14 and 15
            // count user and kernel ticks across all threads.
            let mut fields = data.rsplit_once(')').unwrap().1.split_whitespace().skip(11);
            let ticks = fields.next().unwrap().parse::<u64>().unwrap()
                + fields.next().unwrap().parse::<u64>().unwrap();
            if last.replace(ticks) != Some(ticks) {
                since = Instant::now();
            } else if since.elapsed() >= Duration::from_millis(500) {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    fn output(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap()
    }

    fn wait_for_exit(&mut self) {
        let Some(status) = wait(&mut self.child, LIMIT) else {
            let status = stop(&mut self.child);
            panic!("mount did not exit ({status}): {}", self.output());
        };
        assert!(
            status.success(),
            "mount exited with {status}: {}",
            self.output()
        );
    }

    fn unmount(&mut self) {
        let out = run(Command::new("fusermount3").arg("-u").arg(&self.point));
        if !out.status.success() {
            stop(&mut self.child);
        }
        assert!(
            out.status.success(),
            "unmount failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        self.wait_for_exit();
    }
}

impl Drop for Mounted {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            if std::thread::panicking() {
                let _ = self.child.kill();
                let _ = wait(&mut self.child, LIMIT);
                let _ = run(Command::new("fusermount3").arg("-uz").arg(&self.point));
            } else {
                self.unmount();
            }
        }
    }
}

fn make_source(root: &Path) {
    std::fs::create_dir_all(root.join("sub/deep")).unwrap();
    std::fs::write(root.join("hello.txt"), b"hello from stipplefs\n").unwrap();
    std::fs::write(root.join("sub/big.bin"), b"repeating body. ".repeat(9000)).unwrap();
    std::fs::write(root.join("sub/deep/leaf"), b"leaf").unwrap();
    std::fs::write(root.join("sub/deep/empty"), b"").unwrap();
    std::os::unix::fs::symlink("sub/big.bin", root.join("point")).unwrap();
}

fn mount_image(image: &Path, point: &Path) -> Mounted {
    mount_image_with(image, point, &[])
}

fn mount_image_with(image: &Path, point: &Path, extra: &[&str]) -> Mounted {
    start_mount(
        Command::new(ST)
            .arg("mount")
            .arg(image)
            .arg(point)
            .args(["--threads", "4"])
            .args(extra),
        point,
        LIMIT,
    )
}

fn start_mount(cmd: &mut Command, point: &Path, timeout: Duration) -> Mounted {
    std::fs::create_dir_all(point).unwrap();
    let log = point.with_extension("log");
    let file = std::fs::File::create(&log).unwrap();
    let mut child = cmd
        .stdout(file.try_clone().unwrap())
        .stderr(file)
        .spawn()
        .unwrap_or_else(|e| panic!("{cmd:?}: {e}"));
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            panic!(
                "mount exited with {status}: {}",
                std::fs::read_to_string(&log).unwrap()
            );
        }
        if point.join("hello.txt").exists() {
            return Mounted {
                child,
                point: point.to_path_buf(),
                log,
            };
        }
        if start.elapsed() >= timeout {
            let status = stop(&mut child);
            panic!(
                "mount timed out ({status}): {}",
                std::fs::read_to_string(&log).unwrap()
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[should_panic(expected = "mount failed deliberately")]
fn an_early_mount_exit_reports_its_error() {
    let dir = scratch("exit");
    start_mount(
        Command::new("sh").args(["-c", "echo 'mount failed deliberately' >&2; exit 17"]),
        &dir.join("mnt"),
        Duration::from_secs(2),
    );
}

#[test]
#[should_panic(expected = "mount timed out")]
fn a_stalled_mount_is_stopped() {
    let dir = scratch("stalled");
    start_mount(
        Command::new("sleep").arg("60"),
        &dir.join("mnt"),
        Duration::from_millis(200),
    );
}

fn prepare_tree(tag: &str) -> Option<(Scratch, PathBuf, PathBuf)> {
    let dir = prepare(tag)?;
    let src = dir.join("src");
    make_source(&src);
    let image = dir.join("image.stipple");
    let built = run(Command::new(MK).arg(&src).arg(&image).args([
        "--block-size",
        "4096",
        "--chunk-size",
        "4096",
        "--level",
        "3",
    ]));
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    Some((dir, src, image))
}

#[test]
fn a_mounted_image_presents_the_recorded_tree() {
    let Some((dir, src, image)) = prepare_tree("tree") else {
        return;
    };
    let point = dir.join("mnt");
    let _m = mount_image(&image, &point);

    assert_eq!(
        std::fs::read(point.join("hello.txt")).unwrap(),
        std::fs::read(src.join("hello.txt")).unwrap()
    );
    assert_eq!(
        std::fs::read(point.join("sub/big.bin")).unwrap(),
        std::fs::read(src.join("sub/big.bin")).unwrap()
    );
    assert_eq!(std::fs::read(point.join("sub/deep/leaf")).unwrap(), b"leaf");
    assert_eq!(
        std::fs::read(point.join("sub/deep/empty")).unwrap(),
        Vec::<u8>::new()
    );
    assert_eq!(
        std::fs::read_link(point.join("point")).unwrap(),
        Path::new("sub/big.bin")
    );

    let mut names: Vec<String> = std::fs::read_dir(point.join("sub/deep"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, vec!["empty", "leaf"]);
}

#[test]
fn attributes_match_and_writes_are_refused() {
    let Some((dir, src, image)) = prepare_tree("attrs") else {
        return;
    };
    let point = dir.join("mnt");
    let _m = mount_image(&image, &point);

    let want = std::fs::metadata(src.join("sub/big.bin")).unwrap();
    let got = std::fs::metadata(point.join("sub/big.bin")).unwrap();
    assert_eq!(want.len(), got.len(), "size must match");
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        want.permissions().mode() & 0o7777,
        got.permissions().mode() & 0o7777
    );

    for outcome in [
        std::fs::write(point.join("new.txt"), b"x").err(),
        std::fs::create_dir(point.join("newdir")).err(),
        std::fs::remove_file(point.join("hello.txt")).err(),
        std::fs::rename(point.join("hello.txt"), point.join("moved")).err(),
    ] {
        let e = outcome.expect("a modifying operation must fail");
        assert_eq!(e.raw_os_error(), Some(30), "expected EROFS, got {e}");
    }
    assert!(
        point.join("hello.txt").exists(),
        "the image must be unchanged"
    );
}

#[test]
fn file_identity_is_stable_across_remounts() {
    let Some((dir, _src, image)) = prepare_tree("identity") else {
        return;
    };
    let point = dir.join("mnt");
    use std::os::unix::fs::MetadataExt;

    let first = {
        let _m = mount_image(&image, &point);
        (
            std::fs::metadata(point.join("hello.txt")).unwrap().ino(),
            std::fs::metadata(point.join("sub/deep/leaf"))
                .unwrap()
                .ino(),
        )
    };
    let second = {
        let _m = mount_image(&image, &point);
        (
            std::fs::metadata(point.join("hello.txt")).unwrap().ino(),
            std::fs::metadata(point.join("sub/deep/leaf"))
                .unwrap()
                .ino(),
        )
    };
    assert_eq!(
        first, second,
        "inode numbers must not change between mounts"
    );
}

#[test]
fn concurrent_readers_all_see_correct_content() {
    let Some((dir, src, image)) = prepare_tree("concurrent") else {
        return;
    };
    let point = dir.join("mnt");
    let _m = mount_image(&image, &point);

    let want = std::fs::read(src.join("sub/big.bin")).unwrap();
    let target = point.join("sub/big.bin");
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                for _ in 0..8 {
                    assert_eq!(std::fs::read(&target).unwrap(), want);
                }
            });
        }
    });
}

/// An image holding one of every kind the format defines, plus an extended
/// attribute and a known modification time.
fn every_kind_image() -> Vec<u8> {
    use stipplefs::write::{Builder, DeviceKind, Node, Options, SpecialKind};

    let mut b = Builder::new(Options {
        block_size: 4096,
        level: 3,
        ..Options::default()
    })
    .unwrap();
    b.insert(
        b"hello.txt",
        Node::File {
            content: b"hello from stipplefs\n".to_vec(),
            mode: 0o644,
            uid: 0,
            gid: 0,
            link_group: None,
        },
    )
    .unwrap();
    b.insert(
        b"dir",
        Node::Directory {
            mode: 0o755,
            uid: 0,
            gid: 0,
        },
    )
    .unwrap();
    b.insert(
        b"link",
        Node::Symlink {
            target: b"hello.txt".to_vec(),
            uid: 0,
            gid: 0,
        },
    )
    .unwrap();
    b.insert(
        b"pipe",
        Node::Special {
            kind: SpecialKind::Fifo,
            mode: 0o644,
            uid: 0,
            gid: 0,
        },
    )
    .unwrap();
    b.insert(
        b"sock",
        Node::Special {
            kind: SpecialKind::Socket,
            mode: 0o644,
            uid: 0,
            gid: 0,
        },
    )
    .unwrap();
    b.insert(
        b"chr",
        Node::Device {
            kind: DeviceKind::Char,
            rdev: 0x0103,
            mode: 0o600,
            uid: 0,
            gid: 0,
        },
    )
    .unwrap();
    b.insert(
        b"blk",
        Node::Device {
            kind: DeviceKind::Block,
            rdev: 0x0800,
            mode: 0o600,
            uid: 0,
            gid: 0,
        },
    )
    .unwrap();
    b.set_xattrs(
        b"hello.txt",
        vec![(b"user.marker".to_vec(), b"kept".to_vec())],
    );
    b.set_mtime(b"hello.txt", 1_600_000_000);
    b.build().unwrap()
}

#[test]
fn the_mount_presents_every_kind_with_its_own_type() {
    use std::os::unix::fs::FileTypeExt;

    let Some(dir) = prepare("kinds") else {
        return;
    };
    let image = dir.join("all.stipple");
    std::fs::write(&image, every_kind_image()).unwrap();
    let point = dir.join("mnt");
    let _m = mount_image(&image, &point);

    let check = |name: &str, want: &str| {
        let meta = std::fs::symlink_metadata(point.join(name)).unwrap();
        let t = meta.file_type();
        let got = if t.is_dir() {
            "dir"
        } else if t.is_symlink() {
            "symlink"
        } else if t.is_fifo() {
            "fifo"
        } else if t.is_socket() {
            "socket"
        } else if t.is_char_device() {
            "char"
        } else if t.is_block_device() {
            "block"
        } else {
            "file"
        };
        assert_eq!(got, want, "{name} was presented as {got}");
    };
    check("hello.txt", "file");
    check("dir", "dir");
    check("link", "symlink");
    check("pipe", "fifo");
    check("sock", "socket");
    check("chr", "char");
    check("blk", "block");

    use std::os::unix::fs::MetadataExt;
    let chr = std::fs::symlink_metadata(point.join("chr")).unwrap();
    assert_eq!(chr.rdev(), 0x0103, "the character device lost its number");
    let blk = std::fs::symlink_metadata(point.join("blk")).unwrap();
    assert_eq!(blk.rdev(), 0x0800, "the block device lost its number");
}

#[test]
fn the_mount_reports_times_and_attributes_and_refuses_to_change_them() {
    use std::os::unix::fs::MetadataExt;

    let Some(dir) = prepare("xattr") else {
        return;
    };
    let image = dir.join("all.stipple");
    std::fs::write(&image, every_kind_image()).unwrap();
    let point = dir.join("mnt");
    let _m = mount_image(&image, &point);
    let file = point.join("hello.txt");

    let meta = std::fs::symlink_metadata(&file).unwrap();
    assert_eq!(
        meta.mtime(),
        1_600_000_000,
        "the mount reported a different modification time"
    );

    if have("getfattr") {
        let out = run(Command::new("getfattr")
            .args(["-n", "user.marker", "--only-values"])
            .arg(&file));
        assert!(
            out.status.success(),
            "reading the attribute failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "kept",
            "the mount reported a different attribute value"
        );
    }
    if have("setfattr") {
        let out = run(Command::new("setfattr")
            .args(["-n", "user.marker", "-v", "changed"])
            .arg(&file));
        assert!(
            !out.status.success(),
            "the mount allowed an attribute to be changed"
        );
        let message = String::from_utf8_lossy(&out.stderr).to_lowercase();
        assert!(
            message.contains("read-only") || message.contains("read only"),
            "changing an attribute failed for the wrong reason: {message}"
        );
    }
}

/// Bytes that do not repeat, so every chunk is stored once.
fn noise(n: usize, seed: u64) -> Vec<u8> {
    let mut s = seed | 1;
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 24) as u8
        })
        .collect()
}

#[test]
fn a_file_with_a_gap_fails_to_read_after_warming() {
    use std::os::unix::fs::FileExt;
    use stipplefs::format::SectionKind;

    let Some(dir) = prepare("gap") else {
        return;
    };
    let src = dir.join("src");
    std::fs::create_dir_all(&src).unwrap();
    let first = noise(70_001, 1);
    let mixed = [noise(5_000, 4), first.clone(), noise(3_333, 5)].concat();
    std::fs::write(src.join("first"), &first).unwrap();
    std::fs::write(src.join("mixed"), mixed).unwrap();
    std::fs::write(src.join("hello.txt"), b"mount is up").unwrap();
    let image = dir.join("image.stipple");
    let built = run(Command::new(MK).args([&src, &image]).args([
        "--chunk-size",
        "4096",
        "--no-compress-metadata",
    ]));
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let mut bytes = std::fs::read(&image).unwrap();
    let opened = stipplefs::read::Image::new(bytes.as_slice(), 0, bytes.len() as u64).unwrap();
    let reader = opened.reader().unwrap();
    let ino = reader.resolve(b"mixed").unwrap();
    assert!(reader.inode(ino).unwrap().extent_count > 1);
    let second = reader.inode(ino).unwrap().payload as usize + 1;
    let section = opened.superblock().section(SectionKind::Extents);
    let start = section.offset as usize;
    let end = start + section.size as usize - 8;
    drop(reader);
    drop(opened);
    bytes[start + second * 24 + 8] ^= 1;
    let digest = twox_hash::XxHash3_64::oneshot(&bytes[start..end]);
    bytes[end..end + 8].copy_from_slice(&digest.to_le_bytes());
    std::fs::write(&image, &bytes).unwrap();
    let patched = stipplefs::read::Image::new(bytes.as_slice(), 0, bytes.len() as u64).unwrap();
    assert!(patched.reader().is_ok(), "the image itself must still open");

    let point = dir.join("mnt");
    let args = ["--warm-workers", "2", "--warm-start", "1000"];
    let mounted = mount_image_with(&image, &point, &args);
    mounted.wait_for_idle();

    for _ in 0..2 {
        assert_eq!(std::fs::read(point.join("first")).unwrap(), first);
        let mixed = std::fs::File::open(point.join("mixed")).unwrap();
        for at in (0..mixed.metadata().unwrap().len()).step_by(4096) {
            let refused = mixed.read_at(&mut [0; 4096], at).unwrap_err();
            assert_eq!(refused.raw_os_error(), Some(libc::EIO), "offset {at}");
        }
    }
}

#[cfg(feature = "metrics")]
#[test]
fn warming_decodes_every_block_before_any_file_is_read() {
    let Some((dir, _src, image)) = prepare_tree("idle") else {
        return;
    };
    let blocks = stipplefs::read::Image::open(&image)
        .unwrap()
        .superblock()
        .block_count;
    assert!(blocks > 1);
    let mut mounted = mount_image_with(
        &image,
        &dir.join("mnt"),
        &["--warm-workers", "2", "--warm-start", &blocks.to_string()],
    );
    mounted.wait_for_idle();
    mounted.unmount();
    let log = mounted.output();
    let count = |name: &str| {
        log.lines()
            .find_map(|line| line.trim().strip_prefix(name))
            .and_then(|value| value.split_whitespace().next())
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or_else(|| panic!("missing {name} in {log}"))
    };
    assert_eq!(count("reads"), 0, "{log}");
    assert_eq!(count("cache misses"), blocks, "{log}");
}

#[test]
fn warming_stores_exactly_the_bytes_each_file_holds() {
    let Some(dir) = prepare("warm") else {
        return;
    };
    let src = dir.join("src");
    std::fs::create_dir_all(src.join("lib")).unwrap();
    // Odd sizes put piece boundaries in the middle of pages, and the last
    // file repeats the first one's bytes so it is made of several extents.
    let first = noise(70_001, 1);
    std::fs::write(src.join("lib/a.so"), &first).unwrap();
    std::fs::write(src.join("lib/b.so"), noise(12_345, 2)).unwrap();
    std::fs::write(src.join("small"), noise(100, 3)).unwrap();
    let mut mixed = noise(5_000, 4);
    mixed.extend_from_slice(&first);
    mixed.extend_from_slice(&noise(3_333, 5));
    std::fs::write(src.join("mixed"), &mixed).unwrap();
    std::fs::write(src.join("hello.txt"), b"mount is up").unwrap();

    let image = dir.join("image.stipple");
    let built = run(Command::new(MK).arg(&src).arg(&image).args([
        "--block-size",
        "8192",
        "--chunk-size",
        "4096",
        "--level",
        "3",
    ]));
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let point = dir.join("mnt");
    let args = [
        "--cache-budget",
        "16384",
        "--warm-workers",
        "2",
        "--warm-start",
        "1000",
    ];
    let mounted = mount_image_with(&image, &point, &args);
    mounted.wait_for_idle();

    for name in ["lib/a.so", "lib/b.so", "small", "mixed", "hello.txt"] {
        for _ in 0..2 {
            assert_eq!(
                std::fs::read(point.join(name)).unwrap(),
                std::fs::read(src.join(name)).unwrap(),
                "{name} read back wrong"
            );
        }
    }
    for _ in 0..2 {
        assert_eq!(
            std::fs::metadata(point.join("lib/missing"))
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::NotFound
        );
    }
}

#[test]
fn a_stop_signal_unmounts_rather_than_leaving_the_mount_disconnected() {
    let Some((dir, _src, image)) = prepare_tree("signal") else {
        return;
    };
    for signal in ["INT", "TERM", "HUP"] {
        let point = dir.join(format!("mnt-{signal}"));
        let mut m = mount_image(&image, &point);
        let sent = run(Command::new("kill")
            .arg(format!("-{signal}"))
            .arg(m.child.id().to_string()));
        assert!(sent.status.success());
        m.wait_for_exit();
        let left: Vec<_> = std::fs::read_dir(&point)
            .unwrap_or_else(|e| panic!("SIG{signal} left {}: {e}", point.display()))
            .collect();
        assert!(left.is_empty(), "SIG{signal} left the image mounted");
    }
}
