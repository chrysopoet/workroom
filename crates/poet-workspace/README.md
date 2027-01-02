# poet-workspace

The core of `poet-workspace`: workspace names and their rules, the two ports it needs from outside, and `Workspaces`, which makes every decision. It depends on nothing, and no adapter ([workspaces ADR](../../docs/adr/workspaces.md)).

## Use

```rust
let workspaces = poet_workspace_fs::workspaces(&poet_workspace_fs::here()?);
let workspace = workspaces.locate(&working_dir)?;            // Error::NoWorkspace when there is none
let product = poet_workspace::Product::parse("bench")?;
let _hold = workspaces.hold(&workspace.name, &product)?;     // keep it until the product stops
let data = workspaces.data_dir(&workspace.name, &product)?;  // ~/.chrysopoet/workspaces/<name>/bench/
```

| `Workspaces` call | Does |
|---|---|
| `find_main_dir(start)` | The main directory to propose: the nearest repository root upwards, never the home directory, else `start` |
| `suggest(dir)` | A name for `dir` that no workspace has: the name of the folder it resolves to, made safe, with `-2`, `-3` added when taken |
| `suggest_name(base)` | The same from a text: `base` made safe, with `-2`, `-3` added when taken. No folder is read ([workspaces ADR](../../docs/adr/workspaces.md)) |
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
| `Registry` | Where workspaces are recorded, and their holds | `FsRegistry` in [`poet-workspace-fs`](../poet-workspace-fs/README.md), `MemoryRegistry` in [`poet-workspace-testkit`](../poet-workspace-testkit/README.md) |
| `Directories` | What the file system says about a directory | `FsDirectories`, `FakeDirectories` |

## Rules

- **A name** is 1 to 64 ASCII letters, digits, `_`, `-` and `.`. It starts with a letter or a digit, does not end with `.`, and is not a name Windows keeps for a device. Names are unique whatever their letter case. A product name follows the same rules and is not `meta` (the reserved record folder name).
- **A directory has one workspace,** recorded by its real path, and a directory inside another workspace needs `nested`.
- **Never a main directory:** the root of the file system, the home directory, and anything inside the folder of the products' data, which the `Registry` gives ([workspaces ADR](../../docs/adr/workspaces.md)).
- **A held workspace** is not renamed or deleted. Moving it is allowed, because its folder stays.
- **Errors** are the cases of `Error`. They say what happened and nothing about a command line.

## Test

`tests/rules.rs` checks every rule with the in-memory registry and fake directories, including the behaviour criteria of the workspaces ADR that need no real file system.
