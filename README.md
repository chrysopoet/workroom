# workroom

Cross-tool project workspaces, per-product data directories and live-process holds. Gives each project one workspace name that every product shares, finds it from any subfolder, and lists, moves, renames and deletes it safely.

Part of the [chrysopoet](https://github.com/chrysopoet) family.

Stage: incubating.

## Why workroom

- **One name for each project.** Every product finds the same workspace name for a project from any folder below its main directory.
- **A data folder for each product.** A product asks for its folder in a workspace, and workroom makes it when it is first asked for.
- **Protected while in use.** A rename or a delete is refused, and names the product, while a running product holds the workspace.
- **Safe main directories.** The home directory, the root of the file system and the folder of the products' data cannot become a workspace's main directory.
- **Created when needed.** A product can make a project's workspace the first time it needs one, and two products starting at once share a single workspace.

### How it works

A workspace is a name and the main directory of a project, recorded in the registry root (default `~/.chrysopoet/workspaces`, overridable via `WORKROOM_ROOT` or `FsRegistry::new` / `FsRegistry::for_products_root`), with a folder beside the record for each product's data. A directory belongs to the workspace of the nearest main directory above it, and a directory inside another workspace needs an explicit choice. The rules are in [the core](crates/workroom/README.md), and the storage and its changes are in [the file-system adapter](crates/workroom-fs/README.md).

A product that works in a workspace holds it with a lock that the system releases when the product stops or dies. A rename or a delete is refused while any product holds the workspace. Use `Workroom::open` to obtain the workspace, product directory and hold together. Other languages can follow the [lock protocol](docs/holds.md). What a product keeps in its folder is its own: workroom never reads it. A product's use of the library is shown in [the consumer test](crates/workroom-consumer/README.md).

## Quick start

### Install

You need Rust 1.89 or newer, with `cargo`. The workspace tests passed locally on macOS and on [Linux and native Windows](https://github.com/chrysopoet/workroom/actions/runs/51095155087). See [platform coverage](docs/holds.md#platform-coverage) for terminal and filesystem limits.

```sh
git clone https://github.com/chrysopoet/workroom
cd workroom
cargo install --path crates/workroom-cli    # puts `workroom` on your PATH
```

### Use

Start at the top of an ordinary project or a Git checkout. Run `workroom propose --dir .` first to check for an existing workspace.

```sh
workroom init --name anvil      # the workspace of this project
workroom show                   # from here or from any folder below it
```

```text
workspace 'anvil' created for /path/to/your/project
folder: ~/.chrysopoet/workspaces/anvil
```

```text
name: anvil
main directory: /path/to/your/project
folder: ~/.chrysopoet/workspaces/anvil
```

### Find or register a project

Use `workroom propose --dir .` for a read-only suggestion. It reports an existing owner first. Otherwise it chooses the nearest Git root below home, falling back to the given folder. The JSON command is an argument array. Use `ensure --dir .` for repeatable setup. It reuses the nearest owner, even for a nested project. `ensure --exact --dir .` requests that exact directory and refuses an existing ancestor. Use `init --nested --name NAME --dir .` to explicitly create a child. `show --dir . --explain` follows links and shows the winning registration.

List order is by name, or by directory with `--tree`. A star marks the current workspace. Combine `--missing` and `--in-use` to intersect filters. Only `--in-use` and `--long` check holders. `--names` prints one healthy name per line and excludes tree and long views. JSON always includes full rows, the filtered count and any inspection issues.

### Move, rename or retire

After relocating files, run `workroom move anvil --dir . --dry-run` at the new root. Only the registration changes. Review `workroom rename anvil forge --dry-run` to see where product data would move. Before deletion use `workroom delete anvil --dry-run` and back up the listed data. Project files stay in place. Run `workroom doctor` after an interruption.

See the [CLI guide](docs/cli.md), [automation examples](docs/automation.md), [product integration](docs/integration.md), [storage layout](docs/storage.md) and [troubleshooting guide](docs/recovery.md).

### Automation

Read `workroom schema` for the installed version, arguments, effects, prompts, exits and closed JSON outputs. Interface version 2 adds workspace state and list issues. Pin the interface version when validating responses. Treat new fields in closed objects as breaking changes.

On failure read `error.code` and `error.details` from stderr. For a closed output after a change, exit 141 and `committed: true` mean the change took effect. Inspect the registry before retrying.

Use `--non-interactive --json` together for automation. Supply `init --name NAME` and only use `delete NAME --yes` after reviewing the data folder. JSON alone allows questions on terminals. Enter accepts a proposed default, EOF cancels, and deletion needs the exact name including case, with no surrounding spaces.

### Inspect a damaged registry

Use `workroom list --json` to see readable registrations and any `issues` with their names, paths and messages. `workroom show NAME` still works for an independent healthy entry. Restore damaged records from a trusted copy before changing registrations or resolving ownership. Preserve product folders during recovery.

Workspace JSON now includes `state` (present, missing, inaccessible or unknown). Update validators that reject new fields. Only `present` sets `exists` to true. A directory can be inaccessible even when it still exists. Workroom resolves links and requires UTF-8 main directories so a move or registration can round-trip the path.

## Explore further

- **Commands and formats:** `workroom --help` lists the commands, and `workroom schema` prints every `--json` output and every error code.
- **Decisions:** the design is in [`docs/adr/`](docs/adr/), starting with [ADR bnsa](docs/adr/2026-12-03-153254-bnsa-workroom-workspaces-for-every-product.md).
- **Crates:** each has its own README in [`crates/`](crates/): [core](crates/workroom/README.md), [file-system adapter](crates/workroom-fs/README.md), [terminal prompts](crates/workroom-prompt/README.md), [command](crates/workroom-cli/README.md), [test kit](crates/workroom-testkit/README.md), [consumer test](crates/workroom-consumer/README.md).

## License

Dual-licensed under MIT or Apache-2.0. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
