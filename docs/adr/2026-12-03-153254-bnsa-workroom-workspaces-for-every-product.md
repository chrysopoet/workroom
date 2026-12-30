+++
id = "chrysopoet/workroom/bnsa"
area = "product"

[[claim]]
id = "c1"
text = "When two workspaces contain the same relative path, evidence resolves only within its owning workspace and a cross-workspace reference is refused."
check = "test crates/workroom-fs/tests/fs.rs::compounder_workspace_evidence"
+++
# workroom: workspaces for every product

## Context

Almost every chrysopoet product stores output data in files, and that data is kept by project: the measurements of one project are not those of another. Something has to say which project a directory belongs to, and where a product keeps its data for it.

- **The job is the same in every product.** Name a workspace, register its main directory, find the workspace of any directory below it, keep the data in a folder for it, and offer `init` and `list`, `move`, `rename` and `delete` commands. Written once, it is about 900 lines with their tests.
- **A program may have workspaces of its own,** with more in them than a name and a folder, such as several folders, a trust level or a default. It keeps what is its own, and adopts the shared part.
- **Each product that wants one would copy it.** Organisation ADR kftc says that a crate two products would share becomes a product, or each keeps its own copy. With a copy in every product, a project could have a different name in each of them.

The decisions below were made with the user on 2026-12-03.

## Current State

**Stage:** incubating.

### What it is

- **workroom owns the identity and the location of a workspace, and nothing else.** It keeps the registry of workspaces, finds the workspace that a directory belongs to, gives each product the data directory it keeps for a workspace, and creates, lists, shows, moves, renames and deletes workspaces. It does not read or write a product's data, and it knows nothing of what the data means.
- **One registry for every product.** A project has one workspace name everywhere, so `ledgerbook` and `weighhouse` agree that a folder is "anvil".
- **A workspace has one main directory.** It has a unique name and exactly one main directory, recorded as a real path, so a link to the folder and the folder are one workspace. A project that lives in several folders has one workspace when the folder that holds them all is its main directory. A directory belongs to the workspace of the nearest main directory at or above it, and a directory inside another workspace needs an explicit `nested`.
- **Some directories are never a main directory:** the root of the file system, the home directory, and any directory inside `~/.chrysopoet`. `create` and `move_to` refuse them with `RefusedDirectory`, which the command reports as `refused_directory` with exit code 2. A folder below the home directory is allowed, since that is where projects are. The rule is in the core, so every product gets it, and a program may refuse more directories before it asks workroom.
- **A workspace is one folder, with a folder for each product below it:** `~/.chrysopoet/workspaces/<name>/<product>/`. The folder is named by the workspace name, and workroom gives the path. What a product keeps that is not per project stays in `~/.chrysopoet/<product>/`. The `workspaces` folder keeps a workspace from ever having the name of a product's own folder.
- **Serialize registration changes and hold acquisition.** Take an exclusive lock on the stable `workspaces/.registry.lock` file before reading registrations for create, move, rename or delete. Keep it through publication. Acquire the same lock before resolving a workspace for a product, then take the product's shared lock before releasing the registry lock. Never unlink the registry lock. Once held, a product needs no registry lock to release its hold. Ordinary discovery remains read-only. A move changes the registered main directory while retaining product data and existing holds. Upgrade all writers and holders together after stopping older clients, whose acquisition could race a mutation.
- **The folders are the registry.** workroom's own record of a workspace, its main directory, is a file in `~/.chrysopoet/workspaces/<name>/workroom/`. A folder in `workspaces/` is a workspace when that record is in it, so there is no other file to keep in step with the folders.
- **A workspace moves as one.** `rename` is one atomic rename of the workspace's folder, and `delete` moves the folder out of the way in one step and then removes it. `move`, which changes the main directory, rewrites the record by renaming a finished copy into place. None of them needs to know which products have data there, so they work for products that are not built yet.
- **A running product holds its workspace.** A product that works in a workspace calls `hold` and keeps what it returns until it stops. That is a lock on a file, `in-use`, in the product's folder for the workspace. `rename` and `delete` try the lock of every product folder in the workspace, and refuse, naming the product, if one is held. A lock is gone when its holder stops or dies, so none is ever left behind. Product locks are shared for the lifetime of the hold. A caller in any language follows the same acquisition order. A product that does not hold the lock is not protected.
- **Creating is explicit, and policy is the caller's.** The library returns "no workspace" for a directory that has none. `propose(start)` gives the main directory and the name to offer, and changes nothing. `locate_or_create(start)` returns the workspace that `start` belongs to, or creates the proposal, not nested, and says whether it did. A product that makes a workspace on first use calls `locate_or_create`, and asks the user the same questions as the command, through the `workroom-prompt` crate. The caller decides whether there is a terminal to ask on. When two products create the same workspace at once, the one that loses finds the winner's, and makes only one.
- **The workspace commands are in workroom's own command only:** `workroom init`, `list`, `show`, `move`, `rename` and `delete`. Another product has none of them.
- **Not in workroom:** what is a program's alone, such as a trust level, a default workspace, or a rule that a workspace with a run in progress is not deleted. A program that has those keeps them, and adapts to workroom through a port.
- **Tier 0.** It depends on no other product, and every product may depend on it, so it is public before any product that uses it.

### Interface

- **Core, `workroom`:** the domain types (a validated workspace name, a workspace with its name and main directory), the rules for a name, and a `Registry` port that says what the core needs from storage. The calls are verbs: `create`, `suggest`, `suggest_name`, `propose`, `locate`, `locate_or_create`, `list`, `show`, `move`, `rename`, `delete`, `hold`, and `data_dir`, the folder of a product for a workspace, which is made, private to its owner, when it is first asked for. `suggest(dir)` resolves `dir` first, so `.` or a link is named after the folder it points to. `suggest_name(base)` makes a free name from a text, by the same rule, and reads no folder.
- **A name** is 1 to 64 ASCII letters, digits, `_`, `-` and `.`, starts with a letter or a digit, does not end with `.`, is not a name that Windows keeps for a device, and is unique whatever its letter case. These are the rules of ledgerbook, carried over.
- **Errors** are cases a caller can match: no such workspace, no workspace for this directory, name taken, invalid name, directory already has one, directory inside another, no such directory, refused directory, not confirmed, and in use, which names the product that holds the workspace. They say what happened and carry no flag or command. The command adds what to do next.
- **Command output** follows the project's command-line rules: `--json` on every command, `schema` printing the JSON Schema of every output, errors with stable codes, and the exit codes of the principles.

### Crates

Named under organisation ADR kftc.

| Crate | Is | Depends on |
|---|---|---|
| `workroom` | The core: types, rules, the `Registry` port, and the calls above | nothing |
| `workroom-fs` | The adapter of the port: folders, files and locks, private to their owner, with changes made by renaming a finished copy into place. The locks are the standard library's | `workroom` |
| `workroom-prompt` | The questions workroom puts to a user on a terminal: the main directory and the name of a new workspace, and the confirmation of a deletion. It reads and writes through parameters, and never decides whether there is a terminal | `workroom` |
| `workroom-cli` | The `workroom` command, an adapter that holds no logic another caller would need | `workroom`, `workroom-fs`, `workroom-prompt` |
| `workroom-testkit` | An in-memory registry, and the contract that every registry passes | `workroom` |
| `workroom-consumer` | No code: tests that use only the library crates, as another product would | none (its tests use the library crates) |

- **Every library crate** has `#![warn(missing_docs)]`.
- **A test of the dependencies** fails on one a crate must not have, as in the other products.
- **One implementation.** No product keeps a copy of this code. The command's prompts and the messages with flags are in the command.

### Data and access

- The folders that workroom makes, `workspaces`, each workspace and each product's folder in it, are readable by their owner only, on systems that have such a mode, as in ledgerbook ADR 0009.
- A lock file holds nothing.
- Nothing in the registry is a secret, and workroom stores no command line.

### Criteria

Set before the work, as organisation 0007-product-development.md requires.

- **Behaviour:**
  - Its contract tests cover: a new folder gets a workspace that is then reused; a folder inside a workspace uses it; the nearest of nested workspaces wins; a taken name gets a free one from `suggest`; an odd name is made safe; a folder that does not exist is refused; a link to a folder is the same workspace as the folder; deleting a workspace never touches the user's files; a held lock refuses `rename` and `delete` and names the product; a lock that is dropped, or whose holder dies, no longer refuses; and `rename` and `delete` work on a workspace that holds the folder of a product that workroom has never heard of. A program that adopts workroom judges itself by these.
  - It meets organisation 0006-compatibility.md: macOS, Linux and Windows have their own tests or the checks the project names, and it has a consumer crate.
- **Publish:**
  - It still meets organisation 0006-compatibility.md.
  - Its API has not changed while the chrysopoet products were its only users.
  - The repository is checked for secrets and internal paths, and the name is checked again on crates.io, Homebrew and `chrysopoet/`.

### How the repositories work together

Each product that uses workroom depends on it through a path dependency while they are developed side by side, and through a git tag once it is stable. A program that keeps workspaces of its own uses it through a port in its own core.

### Supported systems and tests

macOS, Linux and Windows. It drives no inference engine, so the runtimes do not apply. Every test needs only the machine, and none needs a model or the internet, so all of them are in the groups that run on the developer's machine, and in CI when CI is turned on.

## Consequences

**Positive**
- A project has one name in every product, and one place to manage it.
- A product gets "where is my data for this project" with one call, and writes none of the logic.
- The workspace commands exist once, so there are not two ways to do the same job.
- A user in a subfolder of a repository chooses the main directory, with the repository root as the default.
- A race between two products starting at once makes one workspace.
- No product can make a workspace that swallows the home directory or another product's data.

**Negative**
- Every product depends on a tier 0 product, and workroom has to be public first.
- A product has to hold its workspace while it works. One that does not is not protected from a `rename` or a `delete`.
- The path of a product's data has a `workspaces` folder in it, so a product's data is kept in two kinds of folder: one per workspace, and `~/.chrysopoet/<product>/` for the rest.
- A program whose workspaces have several folders cannot adopt workroom: a workspace has one main directory.
- `workroom init` in the home directory, outside any repository, is refused and needs `--dir`.
- A project spread over folders with no common parent cannot have one workspace.
- `workroom init --name NAME` on a terminal, in a subfolder of a repository, still asks for the main directory.

## Alternatives considered

- **Each product keeps its own copy.** Nothing to coordinate, but a project gets a different name in each product, and the rules drift. Rejected, as organisation ADR kftc expects.
- **A crate shared between products, with no product around it.** No repository or stage to keep, but organisation ADR kftc gives no home for it, it has no owner, and the commands would still have to live somewhere. Rejected.
- **Make the richest existing workspace the shared one.** It would carry a trust level and a default that no other product needs, and put that program inside every product. Rejected.
- **Each product has its own workspace commands over the shared library.** It is less to learn from one command, but it gives many ways to do one job. Rejected.
- **A layout with the product first,** `~/.chrysopoet/<product>/<workspace>/`. `rename` then has to move the folder of every product, one by one, and an interruption leaves some moved and some not, and `delete` has to find every product that has data. Rejected.
- **A stable id in the folder name,** so that `rename` never moves a folder. It buys nothing once a workspace is one folder, because `rename` is then one atomic rename, and it costs readability. Rejected.
- **No protection for `delete`.** A running product would lose its data under it. Rejected.
- **A file with the process id of the product that runs.** A process that dies leaves it behind, so it has to be told from a live one. Rejected for the lock, which is released by the system.
- **Several directories in a workspace.** `locate` would match any of them, with commands to add and remove them. Rejected: no recorded need, and every product would have to say which directory it means.
- **Leave the refused directories to each program.** Rejected: every product would repeat the rule, or one without it would make a workspace of the home directory.
- **Make the working directory the default main directory.** Rejected: a workspace for a subfolder splits a repository, and `locate` from a sibling folder finds nothing.
- **Each product writes its own steps and questions** from `find_main_dir`, `suggest` and `create`. Rejected: the logic of one function would sit in several places.
- **The questions in the core.** Rejected: the core holds rules, not the words of a terminal.
- **The product makes a free name itself.** Rejected: a second copy of the naming rule.
- **`suggest` falls back to the last part of a path that does not exist.** Rejected: it would hide a mistyped directory behind a name.
