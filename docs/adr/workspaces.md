+++
id = "chrysopoet/workspace/workspaces"
area = "product"

[[claim]]
id = "c1"
text = "When two workspaces contain the same relative path, evidence resolves only within its owning workspace and a cross-workspace reference is refused."
check = "test crates/poet-workspace-fs/tests/fs.rs::compounder_workspace_evidence"
+++
# poet-workspace: cross-tool project workspaces, per-product data directories and live-process holds

## Current State

`poet-workspace` owns workspace identity, main-directory registration, per-product data paths, and live-process holds across tools without reading or interpreting product data.

- **Single registry and folder layout:** each workspace has a unique case-insensitive name (1–64 ASCII `[A-Za-z0-9_.-]`, starting with alphanumeric, not ending with `.`, excluding Windows reserved device names) and one canonical main directory recorded under `<root>/<name>/workroom/` (default registry root `~/.chrysopoet/workspaces`, overridable via `POET_WORKSPACE_ROOT` with backwards-compatible fallback to `WORKROOM_ROOT`, or `FsRegistry::new` / `FsRegistry::for_products_root`). Product data lives under `<root>/<name>/<product>/`; non-workspace product data stays outside `workspaces/`.
- **Ownership and refused roots:** a path resolves to the nearest registered main directory at or above it; nested workspaces require explicit opt-in (`init --nested`). The filesystem root, home directory, and registry root are refused (`RefusedDirectory`, CLI exit code 2).
- **Atomic mutations and live-process holds:** mutations (`create`, `move`, `rename`, `delete`) serialize on an exclusive lock at `workspaces/.registry.lock` (never unlinked). Active products acquire a shared `in-use` lock inside `<root>/<name>/<product>/` under the registry lock before releasing the registry lock; `rename` and `delete` refuse with `in_use` naming holding products while any hold exists, and OS process exit automatically releases holds. `rename` atomically renames the workspace directory, `delete` moves it aside before removal, and `move` atomically replaces the workspace record without touching user project files.
- **Explicit creation and library-first crates:** `poet-workspace` (zero-dependency core types, naming rules, `Registry` port, `create`/`suggest`/`suggest_name`/`propose`/`locate`/`locate_or_create`/`list`/`show`/`move`/`rename`/`delete`/`hold`/`data_dir`, typed errors without CLI wording), `poet-workspace-fs` (private owner-only `0700`/`0600` directories/files and stdlib locks), `poet-workspace-prompt` (interactive terminal prompts decoupled from TTY detection), `poet-workspace-cli` (`poet-workspace` binary with `--json`, `--non-interactive`, `schema`, `doctor`), `poet-workspace-testkit` (in-memory registry and registry contract suite), and `poet-workspace-consumer` (library-only integration tests). All library crates enforce `#![warn(missing_docs)]` and crate dependency boundary tests.

## Rationale & Trade-offs

Centralizing workspace identity, discovery, and live-process locking in a tier-0 product prevents tools from drifting on workspace names or corrupting each other's data during concurrent renames or deletions, while leaving tool-specific policies (trust levels, defaults, run-in-progress guards) to callers.

- **Folder-as-registry with OS file locks** avoids a background daemon or separate index file that can drift out of sync, and ensures crashed processes never leave stale PID files behind.
- **Workspace-first layout (`workspaces/<name>/<product>/`)** makes `rename` a single atomic directory rename and works transparently for products added in the future, at the cost of splitting per-workspace and global product data into two roots.
- **Single main directory per workspace** keeps path ownership unambiguous (`locate` always finds one nearest owner), though multi-root projects without a shared parent directory cannot use one workspace (tracked in open question `Q1`).
- **Explicit registration with `propose`/`locate_or_create`** avoids silently splitting a repository when invoked from a subdirectory, while handling concurrent first-use races cleanly.

## Verification

- `c1`: `cargo test --locked -p poet-workspace-fs --test fs compounder_workspace_evidence`
- Full workspace & registry contract checks: `cargo test --locked --workspace` (covers core rules, `poet-workspace-testkit` contract against `poet-workspace-fs`, lock/hold release on drop and process termination, CLI JSON/schema snapshots, and crate dependency boundaries).
