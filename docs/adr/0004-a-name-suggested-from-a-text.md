---
number: 0004
title: "A name suggested from a text: Workroom::suggest_name"
type: piece
status: Approved
date: 2026-12-06
amends: [0003]
needs: [0001, 0003]
---
# ADR 0004: A name suggested from a text: Workroom::suggest_name

## Context

`Workroom::suggest(dir)` gives a free name for a main directory. Since [ADR 0003](0003-a-proposal-asked-and-created-on-first-use.md) it resolves `dir` first, so `.` or a link is named after the folder it points to. A directory that does not exist is now `no_such_directory`.

A product can need a free name made from a text that is not a folder's: one that keeps a name for its own use (such as `default`) asks for `<folder>-workspace` when a folder has that name. Before ADR 0003 it could pass the text as a path, since `suggest` read only its last part; now that fails. Making the free name itself would copy workroom's rule (made safe, `-2`, `-3`, taken whatever the letter case, and a folder left by a crash counted as taken), which belongs to workroom alone.

## Decision

- **`Workroom::suggest_name(base: &str) -> Result<Name, Error>`:** a name made from `base` as from a folder's name, that no workspace has, by the same rule as `suggest`. It reads no folder.
- **`suggest(dir)` is built on it:** it resolves `dir`, then suggests from the folder's name. Its behaviour does not change.
- **A test** checks that a text needs no folder, is made safe, and gets `-2` when taken.

## Consequences

**Positive**
- A product gets a free name for any base without copying the rule.

**Negative**
- One more method in the core's interface.

## Alternatives considered

- **The product makes the name itself.** A second copy of the naming rule. Rejected.
- **`suggest` falls back to the last part of a path that does not exist.** It would hide a mistyped directory behind a name. Rejected.
