# workroom

The core of workroom: workspace names and their rules, the two ports it needs from outside, and `Workroom`, which makes every decision. It depends on nothing, and no adapter ([ADR bnsa](../../docs/adr/2026-12-03-153254-bnsa-workroom-workspaces-for-every-product.md)).

## Use

```rust
let room = workroom_fs::workroom(&workroom_fs::here()?);
let workspace = room.locate(&working_dir)?;            // Error::NoWorkspace when there is none
let product = workroom::Product::parse("bench")?;
let _hold = room.hold(&workspace.name, &product)?;     // keep it until the product stops
let data = room.data_dir(&workspace.name, &product)?;  // ~/.chrysopoet/workspaces/<name>/bench/
```

| `Workroom` call | Does |
|---|---|
| `find_main_dir(start)` | The main directory to propose: the nearest repository root upwards, never the home directory, else `start` |
| `suggest(dir)` | A name for `dir` that no workspace has: the name of the folder it resolves to, made safe, with `-2`, `-3` added when taken |
| `suggest_name(base)` | The same from a text: `base` made safe, with `-2`, `-3` added when taken. No folder is read ([ADR bnsa](../../docs/adr/2026-12-03-153254-bnsa-workroom-workspaces-for-every-product.md)) |
| `propose(start)` | The workspace to offer for `start`: its real path, the main directory `find_main_dir` gives, and a free name. Changes nothing |
| `locate_or_create(start)` | The workspace `start` belongs to, or the proposal created, not nested; says whether it created it. Another process creating meanwhile is found, not an error |
| `create(name, dir, nested)` | Creates a workspace. Refuses a directory that is never a main directory (see Rules) |
| `locate(dir)` | The workspace whose main directory is `dir` or the nearest one above it |
| `list()`, `show(name)` | Every workspace, or one, with its folder and whether its main directory still exists |
| `move_to(name, dir, nested)` | Points a workspace at another main directory |
| `rename(old, new)`, `delete(name)` | Rename or delete a workspace with every product's data. Refused while it is held |
| `hold(name, product)` | Holds a workspace until what it returns is dropped |
| `data_dir(name, product)` | A product's data directory in a workspace, made when first asked for |

| Port | Is for | Adapters |
|---|---|---|
| `Registry` | Where workspaces are recorded, and their holds | `FsRegistry` in [`workroom-fs`](../workroom-fs/README.md), `MemoryRegistry` in [`workroom-testkit`](../workroom-testkit/README.md) |
| `Directories` | What the file system says about a directory | `FsDirectories`, `FakeDirectories` |

## Rules

- **A name** is 1 to 64 ASCII letters, digits, `_`, `-` and `.`. It starts with a letter or a digit, does not end with `.`, and is not a name Windows keeps for a device. Names are unique whatever their letter case. A product name follows the same rules and is not `workroom`.
- **A directory has one workspace,** recorded by its real path, and a directory inside another workspace needs `nested`.
- **Never a main directory:** the root of the file system, the home directory, and anything inside the folder of the products' data, which the `Registry` gives ([ADR bnsa](../../docs/adr/2026-12-03-153254-bnsa-workroom-workspaces-for-every-product.md)).
- **A held workspace** is not renamed or deleted. Moving it is allowed, because its folder stays.
- **Errors** are the cases of `Error`. They say what happened and nothing about a command line.

## Test

`tests/rules.rs` checks every rule with the in-memory registry and fake directories, including the behaviour criteria of ADR bnsa that need no real file system.
