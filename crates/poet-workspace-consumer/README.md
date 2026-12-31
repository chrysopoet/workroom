# poet-workspace-consumer

A stand-in for a product that keeps its data by workspace. It has no code: its tests are the code. They use the library crates [`poet-workspace`](../poet-workspace/README.md) and [`poet-workspace-fs`](../poet-workspace-fs/README.md) only, never the command, so anything that only the command knows shows up as a test that cannot be written.

## What the test does

1. Finds no workspace for its directory, proposes a main directory and a free name, and creates one.
2. Finds the workspace from a folder below the main directory, holds it, and writes in its data directory.
3. Is refused a rename while it holds the workspace; after it lets go, the rename moves its data with the workspace, and a delete leaves the project untouched.

It is also the shortest example of how a product uses `poet-workspace`: read `tests/consumer.rs`.
