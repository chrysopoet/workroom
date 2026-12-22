# Integrate a product

Decide whether the operation may create a registration. For an inspection that must never create folders use `room.locate(&dir)`. For product work, call `room.open(&dir, &product)` and keep the returned value until all handles and workers finish. Opening can create the product directory. The [consumer test](../crates/workroom-consumer/tests/consumer.rs) shows how to reopen after a rename.

When first-use registration is appropriate, call `locate_or_create` before opening. Concurrent starters serialize the decision. Another client can delete or move the registration between calls. Resolve ownership again and report a change if the selected identity matters. A workspace name is reusable. Avoid retaining paths between operations.

An external client can use [the CLI](automation.md) to ensure a workspace. A subprocess exits too soon to keep the data held. Implement the [lock protocol](holds.md) in the process owning the work. Resolve again under the gate, acquire the product hold, then release the gate. Refuse work if any lock or registry read fails. Never wait for user input under the gate.
