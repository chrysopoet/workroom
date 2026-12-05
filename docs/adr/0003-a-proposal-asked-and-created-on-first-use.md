---
number: 0003
title: "A workspace proposed, asked about, and made on first use"
type: decision
status: Approved
date: 2026-12-05
amends: [0001]
needs: [0001, 0002]
---
# ADR 0003: A workspace proposed, asked about, and made on first use

Approved by the owner on 2026-12-05.

## Context

[ADR 0001](0001-workroom-product.md) makes creating explicit: the library says "no workspace", offers `suggest`, and a product that wants a workspace made on first use calls `create`. Two things go wrong with that today.

- **The steps of making a workspace live in the command.** `workroom init` finds the main directory, suggests a name, asks for it and creates. A product that wants the same on its first use would repeat those steps, and the two would drift apart.
- **The main directory is announced, not asked.** It is the nearest repository root above the working directory ([ADR 0002](0002-one-main-directory-and-refused-directories.md)). `init` prints it and asks only for the name, so a user in `~/dev/mono/services/api` gets a workspace for all of `~/dev/mono` without a choice. The default is right, since a workspace for a subfolder splits a repository, but the user is not asked.

## Decision

### In the core

- **`Workroom::propose(start) -> Proposal`.** A `Proposal` holds `start` (its real path), `main_dir` (what `find_main_dir` gives) and `name` (what `suggest` gives for `main_dir`). It decides nothing and changes nothing.
- **`Workroom::locate_or_create(start) -> Located`.** The workspace `start` belongs to, as `locate` finds it; when there is none, the proposal is created, not nested, under every rule of `create`. `Located` holds the workspace's `Details` and `created`, whether this call made it. When another process creates the same workspace meanwhile, the call that lost locates the winner's instead of failing, a bounded number of times.
- **`suggest(dir)` resolves `dir` first,** as `create` does, so `.` or a link gets the name of the folder it points to.

### Asking the user: `workroom-prompt`

- **A new crate, `workroom-prompt`, holds every question workroom puts to a user,** so each product that makes a workspace asks the same questions. It depends on the core only, reads and writes through parameters, and never decides whether there is a terminal: the caller does.
- **`ask_new_workspace(room, start, dir, name, input, output) -> Choice`** asks each question whose answer was not given:
  - **The main directory,** only when no `dir` was given and the proposal's `main_dir` is not `start`: `Main directory [<main_dir>] ('.' for <start>, or a path):`. An empty answer keeps the proposal; a relative path is taken from `start`.
  - **The name,** when no `name` was given: `Workspace name [<suggestion for the chosen directory>]:`, as `init` asks today.
- **`confirm_deletion`** is the question `workroom delete` asks today, moved here unchanged.

### The command

- **`workroom init` is built on these.** On a terminal it asks every question whose flag is missing (`--dir`, `--name`), so a user in a subfolder of a repository is asked which directory they mean. With no terminal it asks nothing: `--name` is still needed, the main directory is `--dir` or the proposal, and the result names the main directory, as now.

## Consequences

**Positive**
- A product that makes a workspace on first use calls one function, and asks the user the same questions `workroom init` does.
- A user in a subfolder of a repository chooses the main directory, with the repository root as the default.
- A race between two products starting at once makes one workspace.

**Negative**
- One more crate, with its own README and its row in the dependency test.
- `workroom init --name NAME` on a terminal, in a subfolder of a repository, now asks a question it did not ask before.

## Alternatives considered

- **Each product writes its own steps and questions from `find_main_dir`, `suggest` and `create`.** Rejected: the logic of one function in several places.
- **The questions in the core.** Rejected: the core holds rules, not the words of a terminal.
- **Make the working directory the default main directory.** Rejected: a workspace for a subfolder splits a repository, and `locate` from a sibling folder finds nothing.
- **Refuse, with no terminal, to use a main directory other than the working directory unless `--dir` is given.** Rejected: every script would add `--dir .`; the result names the directory instead.
