# workroom-prompt

The questions workroom puts to a user on a terminal, so every product that makes a workspace asks the same ones ([ADR bnsa](../../docs/adr/2026-12-03-153254-bnsa-workroom-workspaces-for-every-product.md)). It depends on the [`workroom`](../workroom/README.md) core only. It reads and writes through parameters and never decides whether there is a terminal: the caller does, and asks only when standard input and standard error are both one.

| Item | Is |
|---|---|
| `ask_new_workspace(room, start, dir, name, input, output)` | Asks what was not given, with workroom's proposal as each default: the main directory when the repository root is not `start` (empty keeps the root, `.` is `start`, a relative path is from `start`), then the name. Returns a `Choice`; nothing is created |
| `Choice` | The main directory and the name the user chose, for `Workroom::create` |
| `confirm_deletion(input, output, name, folder)` | Asks for the workspace's name to be typed; only the exact name confirms |
| `AskError` | `Io` when a question cannot be written or answered, `Workroom` when workroom refuses, such as a directory that does not exist |

## Use

```rust
let choice = workroom_prompt::ask_new_workspace(
    &room, &working_dir, None, None, &mut io::stdin().lock(), &mut io::stderr(),
)?;
let created = room.create(&choice.name, &choice.dir, false)?;
```

## Test

`tests/prompt.rs` answers each question through a buffer, over the in-memory registry and fake directories of [`workroom-testkit`](../workroom-testkit/README.md).
