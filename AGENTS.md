# stipplefs agent rules

stipplefs is a read-only, compressed, deduplicating filesystem image format, and the Rust crate that writes, reads and mounts it. Files are cut into content-defined chunks. Duplicate chunks are stored once in a logical stream, and the stream is split into independently compressed blocks. The crate ships two binaries. `mkstipple` builds images, and `stipple` checks, mounts, extracts and benchmarks them. These rules apply to every change in this repository.

## Format invariants

These properties define the format. A change that breaks one is a bug, even when every test passes.

- `docs/format.md` is the normative description of the on-disk format. The reader, the writer and the independent reference reader in `tests/reference.rs` follow it, never each other. A change to the format changes `docs/format.md` in the same commit.
- An image is untrusted input. The reader validates every field it relies on before it relies on it. It never panics, never loops without bound, never recurses without bound and never allocates more than a caller-controlled limit because of what an image declares.
- Every metadata section and every block carries a digest, and the reader verifies it before it returns or trusts anything that digest covers.
- Reserved fields are written as zero and never reused to carry meaning on their own. A new meaning needs a superblock flag bit, and a reader refuses an image with a flag it does not know. A change that makes older readers misread an image requires a minor or major version bump in `src/format.rs`.
- The writer is deterministic. The same tree, options and timestamp policy produce a byte-identical image on every run, every host and every thread count. Iteration order that can reach the image comes from ordered collections or explicit sorting, never from a hash container.
- A file's extents tile it exactly, and a file's content reads back byte-identical to what was packed.
- A path that `stipple extract` creates always lies under its destination.

## Crate layout

- One crate. Each top-level module has one responsibility. `format` holds the shared layout constants. `read`, `cache` and `source` serve images. `write`, `chunk` and `bcj` build them. `mount` is the FUSE server, and `metrics` holds the counters.
- Cargo features keep the halves independent. `read` and `write` each build alone, and every combination of features builds without warnings. `scripts/feature-matrix.sh` checks this. A new item is gated by the features it actually needs.
- The binaries use only the crate's public API. Logic that a library user would also need belongs in the library, not in `src/bin/`.
- Everything targets Rust edition 2024 on stable. Release binaries are built for x86_64, aarch64 and i686 musl. `usize` may be 32 bits, so every file size, offset and stream position is `u64`, and conversions to `usize` are checked.

## Version control

- This checkout uses jj. Use `jj` for everything and never run `git` directly, because git commands can desync the colocated repository.
- Never push and never open pull requests unless the user explicitly asks.
- Commit messages use the semantic format `type: imperative message` or `type(scope): imperative message`, for example `fix(read): refuse an extent count its section cannot hold`. Keep the first line within 68 characters. Keep bodies short. Reference a GitHub issue only in the body, as `Fixes #N` or `Refs #N`.
- Commit a change once it is a coherent unit and every gate passes. Do not commit work that fails a gate, and do not let more than one task's worth of work pile up uncommitted.
- Run `jj status` and `jj diff` before `jj describe -m "<message>"`, so the commit holds only what you intend. Then run `jj new` to start the next change.
- `openspec/`, `.claude/`, `.agents/` and `.zcode/` are local only and ignored through `.git/info/exclude`. Never track them, and never remove those exclude entries.

## Releases

- Releases go through release-plz only (`.release-plz.toml` and `.github/workflows/release-plz.yml`). It opens a release PR from `main`, and binaries are attached by `.github/workflows/release.yaml`.
- Never run `cargo publish`, never bump the version by hand and never edit `CHANGELOG.md`. release-plz derives all three from the commit messages. `feat` and `fix` commits appear in the changelog, and a `!` or a `BREAKING CHANGE:` footer marks a breaking change.
- `semver_check` is on. A breaking change to a released public API is marked as breaking in its commit message. So is a change that makes a reader refuse images it used to accept.

## Dependencies

- Keep the dependency set small. Every dependency is optional and behind the feature that needs it. Use `default-features = false` and enable only what is used.
- Only crates.io dependencies. No git or path dependencies and no `[patch]` sections.
- Every dependency must build for the musl targets above. Prefer pure Rust.
- Before adding a dependency, confirm that the standard library or an existing dependency cannot do the job in a few lines. Confirm also that it has a permissive license compatible with MIT OR Apache-2.0, is maintained, and downloads nothing at build time. State the result in the commit body.

## Code

- Keep it simple. Do not add abstractions, generics, traits, features or options for cases nothing uses yet. If a change seems to need that, stop and ask first.
- Optimize only with a measurement in hand. When complexity is added for performance, say so in a doc comment or the commit body, together with the measurement.
- Library code must not panic on bad input, whether it comes from an image or from a caller. Return `Error`. Use `expect` only for internal invariants, and write the message as the invariant that was broken.
- Arithmetic on values read from an image, or on sizes that can exceed 4 GiB, is checked or provably bounded. A narrowing cast (`as u32`, `as usize`) needs a bound that is visible at the cast.
- A new public field on a struct that callers build with a literal, such as `write::Options`, is a breaking change. Add a new writer setting as a `Builder` setter instead, unless a breaking release is intended.
- `unsafe` is limited to FFI (`libc`, FUSE) and memory mapping. Every `unsafe` block has a `// SAFETY:` comment that explains why it is sound.

## Comments and documentation

- `#![warn(missing_docs)]` is on. Every public item has a doc comment that says what it is for and how it behaves, with `# Errors` and `# Panics` where they apply.
- No narration and no obvious comments. Write an inline comment only when the code cannot show why: a non-obvious invariant, a kernel or filesystem quirk, or a deliberate trade-off with its measurement.
- User-facing behaviour is documented in `docs/` (a VitePress site). A new or changed flag updates `docs/reference/`, and a change to a workflow updates `docs/guide/`.
- Never reference other filesystem image formats, other projects or their tools in code, comments, docs, scripts or commit messages. Describe the behaviour itself.
- Never reference specifications, planning notes, change names, task numbers or issue appendix labels in code, comments, docs or tests. The code and its documentation stand on their own.
- Do not use em-dashes in any prose, and do not substitute them with `--`, a spaced hyphen or a semicolon. Write complete sentences.

## Tests

- Unit tests live in a `mod tests` at the bottom of their module. Crafted images for reader tests come from the fixture builders in `src/read.rs` (`tests_support`), which encode the format independently of the writer.
- Integration tests in `tests/` exercise the public API and the binaries. Fixtures are built by code, never committed as binary files.
- Test behaviour, not implementation. A test must fail if a user-visible behaviour or a format invariant breaks. Name each test after that behaviour, for example `a_dirent_named_dot_dot_is_refused`.
- A test that guards a fix is seen to fail without the fix before it is committed. A test that already passes on the old code is a regression test, so do not describe it as a guard.
- Tests work only in temporary directories, and they remove everything they create, even on failure.
- Tests that need `/dev/fuse` and `fusermount3` skip with a printed reason when either is missing. They never fail for that reason.
- Tests that need several GiB of data or minutes of time are `#[ignore]`, with a doc comment saying how to run them. The default suite stays fast.
- Benchmarks are not tests. `stipple bench` and `scripts/` measure, and the gates do not run them.

## Validation gates

Run every gate before claiming any work is done and before every commit:

```sh
./scripts/check.sh
```

It runs `cargo fmt --check`, clippy with `-D warnings` for all features and for `read` and `write` alone, the tests for all features, for the full set and for `read` alone, `cargo doc` with `-D warnings`, and the feature matrix. When `docs/` changes, also run `bun run build` in `docs/`.

- Never claim work is done, fixed or passing without running the gates and reading their output. If a gate fails, fix it or report the failure exactly as it appeared. Never silence a lint with `allow` unless the lint is wrong for that spot, and then write the reason next to it.
- Verify behaviour, not only compilation. Run the relevant test, or build an image and read it back, and check the result.
