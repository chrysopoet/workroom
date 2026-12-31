# poet-workspace-cli

The `poet-workspace` command. It parses arguments, calls [`poet-workspace`](../poet-workspace/README.md) with the adapters of [`poet-workspace-fs`](../poet-workspace-fs/README.md), and prints the answer; it holds no logic another caller would need. The exact options of each command are printed by `poet-workspace <command> --help`, and `poet-workspace --help` ends with how to start.

## Commands

| Command | Does |
|---|---|
| `init` | Creates the workspace of this directory. The proposed main directory is the nearest one upwards with a `.git`, never the home directory, else this one; the proposed name is a free one. On a terminal, the main directory (when it is not this directory) and the name are asked unless `--dir` and `--name` give them ([workspaces ADR](../../docs/adr/workspaces.md)); with no terminal, `--name` is needed and `--dir` or the proposal gives the main directory. `--nested` allows a directory inside another workspace. The root, the home directory and anything inside `~/.chrysopoet` are refused (`refused_directory`) |
| `list` | Every workspace and its main directory; a directory that no longer exists is marked `(missing)` |
| `show [NAME]` | One workspace: by default, the one this directory belongs to |
| `move NAME` | Points a workspace at another main directory: `--dir`, or the one `init` would find from here |
| `rename OLD NEW` | Renames a workspace with every product's data |
| `delete NAME` | Deletes a workspace and every product's data. Asks for the name to be typed, or takes `--yes`. The main directory is never touched |
| `schema` | Prints the JSON Schema of every `--json` output, and every error code |

`rename` and `delete` are refused while a product holds the workspace (error code `in_use`).

## Behaviour

- **`--json`** is on every command. Text is for people and may change; `poet-workspace schema` is the reference for the JSON.
- **Streams:** results go to standard output; prompts and errors to standard error.
- **An error** is one line, `poet-workspace: <message>`, or with `--json` an object with a stable `code` and a `message`. Callers match the `code`.
- **Exit codes:** 0 done; 1 failed for a reason outside the request (the home directory, a disk); 2 the request was wrong or refused; 141 output closed. There are no product-specific codes.
- **Prompts** appear only when standard input and standard error are both a terminal. In a script, pass `init --name` and `delete --yes`.

## Test

End-to-end tests run the real binary against a scratch home. They check the exit codes, standard output and the `--json` shape of each command against the schema, the prompts, a held workspace, a closed output, and compare the whole `schema` document with a stored snapshot (`UPDATE_SNAPSHOTS=1` writes it after an intended change). A test reads each component's manifest and fails when one depends on a component it must not. A test runs the Use example of the main README.
