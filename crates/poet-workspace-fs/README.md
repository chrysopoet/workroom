# poet-workspace-fs

The file-system adapter of `poet-workspace`. It implements the `Registry` and `Directories` ports of [`poet-workspace`](../poet-workspace/README.md), and composes them for the program that runs ([workspaces ADR](../../docs/adr/workspaces.md)).

## Use

```rust
let place = poet_workspace_fs::here()?;                                      // home and working directories, as real paths
let room = poet_workspace_fs::workroom(&place);                              // default registry under ~/.chrysopoet/workspaces
let custom = poet_workspace_fs::workroom_with(&place, FsRegistry::for_products_root(dir)); // custom root
```

## Layout

```
~/.chrysopoet/workspaces/
  <name>/                  the workspace folder
    workroom/workspace     the real path of the main directory
    <product>/             a product's data directory
      in-use               locked, shared, while the product holds the workspace
```

- **A folder is a workspace** when its name is a valid name and its record exists. Any other folder, such as a hidden one being built or deleted, is not. A folder without a record still holds its name.
- **Every change is one step:** a new workspace is built in a hidden folder and renamed into place; a new main directory is written beside the record and renamed over it; a deleted workspace is renamed out of the way before it is removed.
- **A hold** is a shared lock on `in-use`, so several programs hold one workspace at once. A rename or a delete tries an exclusive lock on each product's `in-use`, and is refused when one is held. The system releases a lock when its holder stops or dies. Follow the [registry and product lock protocol](../../docs/holds.md) during acquisition.
- **The folders are for their owner only** (mode 700) on systems that have such a mode.
- **The home directory** is the user's home on every system, as the standard library finds it.
- **The folder of the products' data** defaults to `~/.chrysopoet`: no main directory is inside it. `FsRegistry::for_products_root(dir)` uses `dir` for product data and `dir/workspaces` for workspaces; `FsRegistry::new(root)` uses `root` directly; `FsRegistry::from_env_or_home(home)` honors `POET_WORKSPACE_ROOT` (with fallback to `WORKROOM_ROOT`) when set to an absolute path.

## Test

The registry contract of [`poet-workspace-testkit`](../poet-workspace-testkit/README.md), run against real folders, and what only a real file system shows: links, modes, temporary folders, a folder without a record, the user's files after a delete, and a lock whose holder process is killed.
