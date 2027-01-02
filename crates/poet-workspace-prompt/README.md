# poet-workspace-prompt

The questions `poet-workspace` puts to a user on a terminal, so every product that makes a workspace asks the same ones ([workspaces ADR](../../docs/adr/workspaces.md)). It depends on the [`poet-workspace`](../poet-workspace/README.md) core only. It reads and writes through parameters and never decides whether there is a terminal: the caller does, and asks only when standard input and standard error are both one.

| Item | Is |
|---|---|
| `ask_new_workspace(workspaces, start, dir, name, input, output)` | Asks what was not given, with the workspace proposal as each default: the main directory when the repository root is not `start` (empty keeps the root, `.` is `start`, a relative path is from `start`), then the name. Returns a `Choice`; nothing is created |
| `Choice` | The main directory and the name the user chose, for `Workspaces::create` |
| `confirm_deletion(input, output, name, folder)` | Asks for the workspace's name to be typed; only the exact name confirms |
| `AskError` | `Io` when a question cannot be written or answered, `Workspace` when `poet-workspace` refuses, such as a directory that does not exist |

## Use

```rust
let choice = poet_workspace_prompt::ask_new_workspace(
    &workspaces, &working_dir, None, None, &mut io::stdin().lock(), &mut io::stderr(),
)?;
let created = workspaces.create(&choice.name, &choice.dir, false)?;
```

## Test

`tests/prompt.rs` answers each question through a buffer, over the in-memory registry and fake directories of [`poet-workspace-testkit`](../poet-workspace-testkit/README.md).
