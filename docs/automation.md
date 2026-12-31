# Automate registration and changes

Read `poet-workspace schema` from the installed binary. Check the interface version, then use the command's output definition with the shared definitions. Dry runs use `outputs.preview`. Run with JSON and non-interactive mode together to avoid questions.

```sh
poet-workspace ensure --dir . --non-interactive --json
poet-workspace list --names --json
poet-workspace doctor --json
```

Inspect the findings count even on success. A busy registry needs a new inspection. Read errors on stderr and results on stdout. Exit 2 means refusal or usage, 1 means an operational failure and 141 means a closed output stream. Inspect commitment before repeating any change.

## Review a deletion

Save the preview outside the workspace data in a private location. The example assumes a workspace called anvil. Inspect the JSON and make backups before running the second command.

```sh
poet-workspace delete anvil --dry-run --json > review.json
```

```sh
poet-workspace delete anvil --expect review.json --non-interactive --yes --json
```

Use the same pair of flags for move and rename, omitting `--yes`. Repeat the target arguments exactly. The check compares registration metadata, effects and top-level product names under the registry lock. It does not check product contents. Treat the record stamp as opaque and short-lived. A changed target requires fresh review. For a lost response check `show` and [recovery](recovery.md) first.
