//! A caller's metadata limit refuses oversized sections before allocating.

#![cfg(all(feature = "read", feature = "write", feature = "zstd"))]

use stipplefs::error::Error;
use stipplefs::format::{FLAG_COMPRESSED_METADATA, SectionKind};
use stipplefs::read::Image;
use stipplefs::write::{Builder, Node, Options, Timestamps};

/// An image with compressed metadata, whose name table decodes to far more
/// than it stores.
fn image() -> Vec<u8> {
    let mut b = Builder::new(Options {
        timestamps: Timestamps::Clamp,
        ..Options::default()
    })
    .unwrap();
    for i in 0..200 {
        b.insert(
            format!("a-rather-long-and-repetitive-file-name-{i:04}").as_bytes(),
            Node::File {
                content: vec![i as u8; 100],
                mode: 0o644,
                uid: 0,
                gid: 0,
                link_group: None,
            },
        )
        .unwrap();
    }
    b.build().unwrap()
}

/// The names section's stored content length and the decoded length its
/// frame declares.
fn names_lengths(image: &[u8], img: &Image<'_>) -> (u64, u64) {
    let section = img.superblock().section(SectionKind::Names);
    let at = section.offset as usize;
    let decoded = u64::from_le_bytes(image[at..at + 8].try_into().unwrap());
    (section.size - 8, decoded)
}

fn assert_readers_exceed_limit(img: Image<'static>) {
    let budget = img.default_budget();
    let borrowed = img.reader().map(drop).unwrap_err();
    let owned = img.into_reader(budget).map(drop).unwrap_err();
    assert!(matches!(borrowed, Error::MetadataLimit { .. }));
    assert!(matches!(owned, Error::MetadataLimit { .. }));
    assert_eq!(owned.to_string(), borrowed.to_string());
}

#[test]
fn the_default_limit_accepts_ordinary_images() {
    let mut builder = Builder::new(Options::default()).unwrap();
    let empty = Node::File {
        content: Vec::new(),
        mode: 0o644,
        uid: 0,
        gid: 0,
        link_group: None,
    };
    for dir in 0..200 {
        for file in 0..1000 {
            builder
                .insert(format!("{dir}/{file}").as_bytes(), empty.clone())
                .unwrap();
        }
    }
    let bytes = builder.build().unwrap();
    let img = Image::new(bytes.as_slice(), 0, bytes.len() as u64).unwrap();
    assert_eq!(img.superblock().inode_count, 200_201);
    assert_ne!(img.superblock().flags & FLAG_COMPRESSED_METADATA, 0);
    assert!(img.reader().is_ok());
}

#[test]
fn a_declared_decoded_length_over_the_limit_is_refused() {
    let image = image();
    let mut img = Image::new(image.clone(), 0, image.len() as u64).unwrap();
    let (stored, decoded) = names_lengths(&image, &img);
    assert!(
        decoded > stored,
        "names must compress: {stored} -> {decoded}"
    );
    img.set_metadata_limit(stored);
    assert!(matches!(img.section_data(SectionKind::Names),
        Err(Error::MetadataLimit { section: SectionKind::Names, size, decoded: true, held: 0, limit })
        if size == decoded && limit == stored));
    assert_readers_exceed_limit(img);
}

#[test]
fn a_stored_section_over_the_limit_is_refused() {
    let image = image();
    let mut img = Image::new(image.clone(), 0, image.len() as u64).unwrap();
    let (stored, _) = names_lengths(&image, &img);
    img.set_metadata_limit(stored - 1);
    assert!(matches!(img.section_data(SectionKind::Names),
        Err(Error::MetadataLimit { section: SectionKind::Names, size, decoded: false, held: 0, limit })
        if size == stored && limit == stored - 1));
    assert_readers_exceed_limit(img);
}
