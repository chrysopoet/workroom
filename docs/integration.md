# Integrate a product

Decide whether the operation may create a registration. For an inspection that must never create folders use `workspaces.locate(&dir)`. For product work, call `workspaces.open(&dir, &product)` and keep the returned value until all handles and workers finish. Opening can create the product directory. The [consumer test](../crates/poet-workspace-consumer/tests/consumer.rs) shows how to reopen after a rename.

When first-use registration is appropriate, call `locate_or_create` before opening. Concurrent starters serialize the decision. Another client can delete or move the registration between calls. Resolve ownership again and report a change if the selected identity matters. A workspace name is reusable. Avoid retaining paths between operations.

An external client can use [the CLI](automation.md) to ensure a workspace. A subprocess exits too soon to keep the data held. Implement the [lock protocol](holds.md) in the process owning the work. Resolve again under the gate, acquire the product hold, then release the gate. Refuse work if any lock or registry read fails. Never wait for user input under the gate.

## Private evidence and replay

After checking current access, call `FsRegistry::evidence` with the selected workspace and a relative file path. Pass the independently selected name to `open_evidence`. Each reader keeps an ordinary product hold until dropped. A registration marker in `meta/generation` follows a rename. Reopen using the new name. Replacing the registration or moving the root invalidates the reference. Keep registry and source writers trusted during lookup. These checks coordinate `poet-workspace` clients and cannot prevent hostile filesystem changes.

Keep the 32 bytes from `local_manifest` private. For small bundles, supply fresh references and asset bytes in the original order to `replay_local`. It checks SHA-256 identities and returns the verified layer bytes in memory. The caller manages permissions and authenticates the saved manifest. No source goes to shared storage.

On 26 December 2026 the [portable fixture](../crates/poet-workspace-fs/tests/fs.rs) replayed a synthetic join offline after the source disappeared. The operation version, two input digests and output digest sufficed with fresh destination access. Missing assets and extra payloads failed. Whether a second machine can reproduce a real workload remains open.
