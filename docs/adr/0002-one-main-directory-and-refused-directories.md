---
number: 0002
title: "A workspace keeps one main directory, and some directories are never one"
type: decision
status: Proposed
date: 2026-12-03
amends: [0001]
needs: [0001]
---
# ADR 0002: A workspace keeps one main directory, and some directories are never one

## Context

[ADR 0001](0001-workroom-product.md) left one question open: whether a workspace has several folders. A program whose workspaces had several could not adopt workroom until it did. That program was about to adopt workroom, and its several folders turned out to have no recorded need behind them: they could be made only by hand, and how access works with several was never decided.

That program also never gave a workspace to the root of the file system, to the home directory, or to its own data folder, because a workspace there claims every folder below it. workroom had no such rule: `workroom init` in the home directory, with no repository above it, made a workspace for the whole home, and every project in it then belonged to that one workspace.

The decisions below were made with the user on 2026-12-03.

## Decision

- **A workspace has exactly one main directory.** This answers the open question of ADR 0001. A project that lives in several folders has one workspace when the folder that holds them all is its main directory.
- **Some directories are never a main directory:** the root of the file system, the home directory, and any directory inside the folder of the products' data (`~/.chrysopoet`). `create` and `move_to` refuse them with a new error case, `RefusedDirectory`, and the command reports it as `refused_directory` with exit code 2. A folder below the home directory is allowed: that is where projects are.
- **The rule is in the core.** The `Registry` port gives the folder of the products' data (`locate_data_root`), and `Workroom` decides. Every product gets the rule, and none repeats it.
- **What a program keeps for itself stays its own.** A program may refuse more directories, such as a data folder of its own outside `~/.chrysopoet`, before it asks workroom.

## Consequences

**Positive**
- A program with one folder per workspace adopts workroom without waiting, and workroom stays as small as ADR 0001 made it.
- No product can make a workspace that swallows the home directory or another product's data.

**Negative**
- `workroom init` in the home directory, outside any repository, is now refused, and must be given `--dir`.
- A project spread over folders with no common parent cannot have one workspace.

## Alternatives considered

- **Several directories in a workspace.** `locate` would match any of them, with commands to add and remove them. Rejected: no recorded need, and every product would have to say which directory it means.
- **Leave the refused directories to each program.** Rejected: every product would repeat the rule, or a product without it would make a workspace of the home directory.
