# Work with a project

Start in an ordinary project folder or anywhere under a Git root.

```sh
poet-workspace propose --dir .
poet-workspace ensure --dir .
poet-workspace show --dir . --explain
poet-workspace list --tree
```

Check the proposed root before accepting it. In an ordinary project use the top folder for first registration. For a chosen name use `poet-workspace init --name anvil --dir .` instead of ensure. A nested Git checkout can already have an owner. Request an independent registration from the child with `poet-workspace init --nested --name child --dir .`. The nearest registration wins.

## Relocate a project

Move your project files yourself. From the new root, review the old and new paths and the unchanged data folder.

```sh
poet-workspace move anvil --dir . --dry-run
poet-workspace move anvil --dir .
poet-workspace rename anvil forge --dry-run
```

A move changes registration only. Renaming moves all product data under the new name. Pause holders before renaming or deleting. To retire a workspace, inspect `poet-workspace delete anvil --dry-run` and back up the entire named data folder first. Typing the exact name confirms permanent deletion of that folder. Project files stay in place. See [recovery](recovery.md) if interrupted.
