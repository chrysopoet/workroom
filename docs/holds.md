# Holding a workspace

Use `let opened = workspaces.open(&dir, &product)?;` for an existing workspace. Keep the returned value until all use of `opened.data_dir` finishes. The name and product directory stay stable during a hold. A move can change the main directory. Resolve by directory again after release because a rename or a replacement may have occurred. When your product permits creation, call `locate_or_create` first and handle a missing registration on subsequent open.

## Other languages

The registry root is `~/.chrysopoet/workspaces`. Use the same user account and private directories (mode 0700 on Unix). All lock files are empty and opened for reading and writing without truncation. Never replace or unlink a lock file to release a lock.

1. Open or create `.registry.lock` under the registry root. Take an exclusive lock. Resolve the nearest registered ancestor of the real directory while holding this lock.
2. Check that the selected workspace still has its record. Create the product directory if needed. Open or create `<name>/<product>/in-use` and take a shared lock. Multiple readers can hold the same workspace and product.
3. Release the registry lock immediately. Retain the product handle while using the data. Release by closing the handle. Avoid inheriting or duplicating it into children. The OS releases locks when the last handle closes, including on process death.
4. Create, move, rename and delete require the exclusive registry lock from validation through publication. Rename and delete check every product's existing lock with a nonblocking exclusive attempt. If any is busy, stop and identify that product. Close probe handles before the rename while retaining the registry lock. Treat any other lock failure as an error.

On macOS and Linux use whole-file `flock` with `LOCK_SH` or `LOCK_EX`, adding `LOCK_NB` for probes. On Windows use `LockFileEx` from offset zero over the whole file, including the first byte even on an empty file. Use `LOCKFILE_EXCLUSIVE_LOCK` for exclusive access and `LOCKFILE_FAIL_IMMEDIATELY` for probes. Allow other clients to open the file. Release with `UnlockFileEx` and close.

## Upgrade

Stop older clients before enabling the new protocol. Existing product lock files stay valid, but older clients can begin work during a rename because they skip the registry lock. Update every writer and holder together. Ordinary lookup and listing need no lock. A leftover lock file alone says nothing about whether a holder is alive.

The [consumer](../crates/poet-workspace-consumer/tests/consumer.rs) exercises reopening after rename. The [CLI test](../crates/poet-workspace-cli/tests/cli.rs) checks both directions with Python 3 using `fcntl.flock` on Unix and `LockFileEx` on Windows.

## Platform coverage

On 22 December 2026 the full workspace tests passed locally on macOS and in the manual [Linux and native Windows run](https://github.com/chrysopoet/workspace/actions/runs/51095155087) at `0ba041e`. Earlier Wine checks were separate. The first native run exposed checkout line endings in the schema fixture. The fixture now uses LF on every checkout.

All three systems exercised generated lifecycles, path selection, concurrent registration, cross-process holds, external lock interoperability, unattended CLI behavior and prompt parsing including EOF and exact deletion consent. Only macOS and Linux exercised real pseudo-terminal interactions including replacement during confirmation, Unix modes and non-UTF-8 paths. Interactive Windows console behavior remains unverified. These runs cover local storage. Verify lock semantics separately on network filesystems.
