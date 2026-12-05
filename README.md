# workroom

Workspaces. The room where one project's work is done: where its data is kept, and how any program finds it.

Part of the [chrysopoet](https://github.com/chrysopoet) family. Stage: incubating ([ADR 0001](docs/adr/0001-workroom-product.md)).

## Golden path

A workspace gives a project one name in every product. Run this in the project's directory:

```sh
workroom init --name anvil      # the workspace of this repository
workroom show                   # from here or any folder below it
```

Each product keeps its data for the project in `~/.chrysopoet/workspaces/anvil/<product>/`, and finds it with the library, from any folder of the project. `workroom list`, `move`, `rename` and `delete` manage workspaces.

## Parts

| Component | Is |
|---|---|
| [`workroom`](crates/workroom/README.md) | The core: names, rules, and the ports it needs |
| [`workroom-fs`](crates/workroom-fs/README.md) | Workspace folders, their records and their locks |
| [`workroom-prompt`](crates/workroom-prompt/README.md) | The questions asked on a terminal: a new workspace's main directory and name, and confirming a deletion |
| [`workroom-cli`](crates/workroom-cli/README.md) | The `workroom` command |
| [`workroom-testkit`](crates/workroom-testkit/README.md) | An in-memory registry, fake directories, and the registry contract |
| [`workroom-consumer`](crates/workroom-consumer/README.md) | A test of using workroom as another product would |

## Decisions

The design is recorded in [`docs/adr/`](docs/adr/). Start with [ADR 0001](docs/adr/0001-workroom-product.md).

## Build and test

```sh
cargo install --path crates/workroom-cli    # puts `workroom` on your PATH
cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

Every test needs only the machine: none needs a model or the internet. They are in the local 5-minute group on macOS, and in CI (Linux and Windows) when CI runs.
