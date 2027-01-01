# stipple

<p class="lead">Inspect, mount and extract stipplefs images.</p>

```sh
stipple <COMMAND> [OPTIONS]
```

| Command | What it does |
|---|---|
| [`check`](#check) | Report an image's structure and verify its integrity. |
| [`mount`](#mount) | Mount an image on a directory. |
| [`extract`](#extract) | Write an image's contents to a directory. |
| [`bench`](#bench) | Time random reads served directly by the library, without FUSE. |

## Options every command takes

| Option | Default | Meaning |
|---|---|---|
| `--offset <BYTES>` | `0` | Byte offset of the image within the file. |
| `--length <BYTES>` | rest of the file | Length of the image in bytes. |
| `--metadata-limit <BYTES>` | `268435456` (256 MiB) | Maximum total decoded metadata, including the dictionary. Each section must fit in the remaining budget as stored and as decoded. |
| `--cache-budget <BYTES>` | eight blocks, at least 32 MiB | Bytes of decoded blocks the reader may retain. Cannot be smaller than one block. |
| `--mmap` | off | Map the image instead of reading it, so blocks are taken in place. |

## check

```sh
stipple check <PATH>
```

Prints the superblock fields, each section's size and position, the count of every kind of entry, and how much of the image metadata takes up. It checks directory names, their order and the links between directories. Then it reads every file and verifies every digest, and reports the throughput. A damaged image fails with an error naming what did not match.

## mount

```sh
stipple mount <PATH> <MOUNTPOINT>
```

Mounts the image read-only and serves it until the mountpoint is unmounted. An interrupt, a termination signal or a hang-up unmounts it cleanly before the process exits. See [Mounting](/guide/mounting).

| Option | Default | Meaning |
|---|---|---|
| `--allow-other` | off | Let other users see the mount. Needs `user_allow_other` in `/etc/fuse.conf` when not run as root. |
| `--threads <N>` | `4` | Threads answering requests from the kernel. |
| `--warm-workers <N>` | one per core, at most 12 | Background threads decoding blocks and storing their file bytes in the kernel's page cache. The cap applies only to the default. `0` serves every read on demand. |
| `--warm-ahead <N>` | `2` | Blocks past each read to warm ahead of it. |
| `--warm-start <N>` | the hot region | Blocks at the front of the stream to warm as soon as the mount exists. |

## extract

```sh
stipple extract <PATH> <DESTINATION>
```

Checks the entire directory tree before writing into `DESTINATION`, even when extracting a subtree. An invalid name, a directory with unsorted or duplicate names, or a directory reached twice makes extraction fail before the destination changes. Regular files, directories, symbolic links, named pipes, sockets and devices are recreated with their permissions, modification times and extended attributes, and names that share an inode in the image become hard links again. Names are written byte for byte, whatever their encoding. Ownership is left to the user running the extraction, and creating devices needs the privileges `mknod` needs.

| Option | Meaning |
|---|---|
| `--subtree <PATH>` | Extract only this path within the image. |

## bench

```sh
stipple bench <PATH>
```

Checks the directory tree first and refuses the same invalid trees as `stipple check` and `stipple extract`. Each read picks a regular file uniformly among those large enough for the requested read. Hard links to the same file count once. Within that file every 4,096-byte aligned offset where a full read fits is equally likely. This gives a small eligible file the same weight as a large one.

The `first` and `repeat` passes issue the same reads in the same order through the library. The system may already hold image data, and the block cache may evict blocks between reads. The labels describe the order only.

`open time` and `first read` are in milliseconds. Each pass reports `elapsed` in seconds with its rate in reads/s, then `p50`, `p90` and `p99` latencies in microseconds (`us`). With the `metrics` feature each pass also reports cache hits, cache misses, decoded blocks, phase times in nanoseconds (`ns`) and three byte counts:

- `useful bytes` are the bytes the reads returned.
- `source bytes` are the stored bytes fetched from the image to decode blocks, with each block's 8-byte digest.
- `decoded bytes` are the full lengths of the blocks that were decoded or copied into the cache. Cache hits add nothing.

| Option | Default | Meaning |
|---|---|---|
| `--reads <N>` | `2000` | Reads per pass. Must be positive. |
| `--read-size <BYTES>` | `4096` | Size of each read. Must be positive. |
| `--seed <N>` | `20260908` | Seed, so a run can be repeated exactly. |
