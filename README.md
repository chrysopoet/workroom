# Chrysopoet Workspace (`poet-workspace`)

<p align="center"><img src="docs/emblem.svg" alt="Chrysopoet Workspace emblem" width="96" /></p>

Cross-tool project workspaces, per-product data directories and live-process holds. Gives each project one workspace name that every product shares, finds it from any subfolder, and lists, moves, renames and deletes it safely.

Track: Foundation crate (Rust library & CLI). Looking for ready-to-use local AI tools? Start with [chrysopoet/poet](https://github.com/chrysopoet/poet) (`brew install chrysopoet/tap/poet`).

Part of the [chrysopoet](https://github.com/chrysopoet) family. Stage: public.

## Why poet-workspace

- **One name for each project.** Every product finds the same workspace name for a project from any folder below its main directory.
- **A data folder for each product.** A product asks for its folder in a workspace, and `poet-workspace` makes it when it is first asked for.
- **Protected while in use.** A rename or a delete is refused, and names the product, while a running product holds the workspace.
- **Safe main directories.** The home directory, the root of the file system and the folder of the products' data cannot become a workspace's main directory.
- **Created when needed.** A product can make a project's workspace the first time it needs one, and two products starting at once share a single workspace.

### How it works

A workspace is a name and the main directory of a project, recorded in the registry root (default `~/.chrysopoet/workspaces`, overridable via `POET_WORKSPACE_ROOT` with fallback to `WORKROOM_ROOT`, or `FsRegistry::new` / `FsRegistry::for_products_root`), with a folder beside the record for each product's data. A directory belongs to the workspace of the nearest main directory above it, and a directory inside another workspace needs an explicit choice. The rules are in [the core](crates/poet-workspace/README.md), and the storage and its changes are in [the file-system adapter](crates/poet-workspace-fs/README.md).

A product that works in a workspace holds it with a lock that the system releases when the product stops or dies. A rename or a delete is refused while any product holds the workspace. Use `Workroom::open` to obtain the workspace, product directory and hold together. Other languages can follow the [lock protocol](docs/holds.md). What a product keeps in its folder is its own: `poet-workspace` never reads it. A product's use of the library is shown in [the consumer test](crates/poet-workspace-consumer/README.md).

## Quick start

### Install

You need Rust 1.89 or newer, with `cargo`. The workspace tests passed locally on macOS and on [Linux and native Windows](https://github.com/chrysopoet/workspace/actions/runs/51095155087). See [platform coverage](docs/holds.md#platform-coverage) for terminal and filesystem limits.

```sh
git clone https://github.com/chrysopoet/workspace
cd workspace
cargo install --path crates/poet-workspace-cli    # puts `poet-workspace` on your PATH
```

### Use

Start at the top of an ordinary project or a Git checkout (or use `poet workspace ...` through the unified `poet` CLI).

```sh
poet-workspace init --name anvil      # the workspace of this project
poet-workspace show                   # from here or from any folder below it
```

```text
workspace 'anvil' created for /path/to/your/project
folder: ~/.chrysopoet/workspaces/anvil

name: anvil
main directory: /path/to/your/project
folder: ~/.chrysopoet/workspaces/anvil
```

Use `poet-workspace propose --dir .` to inspect ownership, `ensure --dir .` for repeatable setup, `list --tree` to see nested layouts, `move` / `rename` / `delete --dry-run` before changes, `doctor` to inspect registry health, and `--non-interactive --json` with `poet-workspace schema` for scripts.

## Explore further

- **Go further:** [CLI guide](docs/cli.md), [automation examples](docs/automation.md), [product integration](docs/integration.md), [storage layout](docs/storage.md), [lock protocol](docs/holds.md), and [troubleshooting guide](docs/recovery.md).
- **Commands and formats:** `poet-workspace --help` lists the commands, and `poet-workspace schema` prints every `--json` output and every error code.
- **Decisions:** the design is in [`docs/adr/`](docs/adr/), starting with [workspaces](docs/adr/workspaces.md).
- **Crates:** each has its own README in [`crates/`](crates/): [core](crates/poet-workspace/README.md), [file-system adapter](crates/poet-workspace-fs/README.md), [terminal prompts](crates/poet-workspace-prompt/README.md), [command](crates/poet-workspace-cli/README.md), [test kit](crates/poet-workspace-testkit/README.md), [consumer test](crates/poet-workspace-consumer/README.md).

## License

Dual-licensed under MIT or Apache-2.0. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
