# Holding a workspace

Use `let opened = room.open(&dir, &product)?;` for an existing workspace. Keep the returned value until all use of `opened.data_dir` finishes. The name and product directory stay stable during a hold. A move can change the main directory. Resolve by directory again after release because a rename or a replacement may have occurred. When your product permits creation, call `locate_or_create` first and handle a missing registration on subsequent open.

## Other languages

The registry root is `~/.chrysopoet/workspaces`. Use the same user account and private directories (mode 0700 on Unix). All lock files are empty and opened for reading and writing without truncation. Never replace or unlink a lock file to release a lock.

1. Open or create `.registry.lock` under the registry root. Take an exclusive lock. Resolve the nearest registered ancestor of the real directory while holding this lock.
2. Check that the selected workspace still has its record. Create the product directory if needed. Open or create `<name>/<product>/in-use` and take a shared lock. Multiple readers can hold the same workspace and product.
3. Release the registry lock immediately. Retain the product handle while using the data. Release by closing the handle. Avoid inheriting or duplicating it into children. The OS releases locks when the last handle closes, including on process death.
4. Create, move, rename and delete require the exclusive registry lock from validation through publication. Rename and delete check every product's existing lock with a nonblocking exclusive attempt. If any is busy, stop and identify that product. Close probe handles before the rename while retaining the registry lock. Treat any other lock failure as an error.

On macOS and Linux use whole-file `flock` with `LOCK_SH` or `LOCK_EX`, adding `LOCK_NB` for probes. On Windows use `LockFileEx` from offset zero over the whole file, including the first byte even on an empty file. Use `LOCKFILE_EXCLUSIVE_LOCK` for exclusive access and `LOCKFILE_FAIL_IMMEDIATELY` for probes. Allow other clients to open the file. Release with `UnlockFileEx` and close. Native Windows interoperability still needs verification.

## Upgrade

Stop older clients before enabling the new protocol. Existing product lock files stay valid, but older clients can begin work during a rename because they skip the registry lock. Update every writer and holder together. Ordinary lookup and listing need no lock. A leftover lock file alone says nothing about whether a holder is alive.

The [consumer](../crates/workroom-consumer/tests/consumer.rs) exercises reopening after rename. The Unix [CLI test](../crates/workroom-cli/tests/cli.rs) checks both directions with Python 3 and `fcntl.flock`.
