# Diagnose and recover

Run `poet-workspace doctor` or `poet-workspace doctor --json`. Inspection makes no repairs. If busy, retry later. Stop clients before touching any path and back up the registry. Check paths against that backup. On an older registry without a lock, inspect only while idle.

- For an unavailable project, check permissions and removable volumes before using move.
- For a damaged record, recover the original absolute path from backup. Resolve duplicate roots and case collisions before resuming automation. Preserve all product folders.
- For a staged creation or move, check the published registration first. Quarantine only the specific abandoned staging path outside the registry.
- For unexpected modes check ownership before restoring private permissions. Preserve lock files.

## Interrupted deletion

A refusal or failure before publication leaves the registration intact. Check it with `poet-workspace show NAME`. A successful deletion removes both the registration and its data. A failure with `cleanup_pending` has already released the name. The error supplies the exact remaining path and reports committed status.

1. Never repeat deletion by name after commit. Another project may already own the name. If the response was lost, inspect both the current registration and hidden leftovers.
2. With writers stopped, compare the reported path with the doctor finding. Verify it is the original hidden `.deleting-…` directory directly inside the registry. Stop on links or uncertain identity.
3. Move only that directory to a fresh private quarantine outside the registry. Run doctor again. Verify any replacement registration, its data and the original project files.
4. Remove the quarantined copy only after verifying the backup and deciding no further recovery is needed. The [recovery test](../crates/poet-workspace-fs/tests/transactions.rs) exercises name reuse.
