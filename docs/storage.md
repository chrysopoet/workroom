# Storage

The default registry for the current user is `~/.chrysopoet/workspaces`. Set `POET_WORKSPACE_ROOT` (or legacy `WORKROOM_ROOT`) to an absolute path to override it for the CLI, or construct `FsRegistry::new` / `FsRegistry::for_products_root` directly from Rust. Each workspace owns one folder. Its `workroom/workspace` record contains the absolute UTF-8 main directory. Each sibling product folder belongs to that product. Back up the entire workspace with clients stopped. Keep directories private (0700 on Unix).

Registration publishes a staged folder by rename. Move replaces the record with a staged file. Rename changes the workspace folder name. Deletion first renames the entire folder to a hidden cleanup path, releasing the original name. A crash can leave staged files or cleanup folders. See [recovery](recovery.md).

An empty lock file can outlive a process. Only a live lock establishes use. Follow the [protocol](holds.md) when combining tools.
