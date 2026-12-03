# workroom-testkit

Test support for workroom. It depends on the [`workroom`](../workroom/README.md) core only, and only tests depend on it.

| Item | Is |
|---|---|
| `MemoryRegistry` | A `Registry` in memory. Clones share one registry; `claim` holds a name without a workspace, as a folder left by a crash would |
| `FakeDirectories` | A `Directories` described by the test: `with_dir`, `with_repository`, `with_link`, `without_dir` |
| `registry_contract(fresh)` | The cases every `Registry` passes, so that any can stand in for another. `fresh` returns an empty registry and two directories that exist |

## Use

```rust
workroom_testkit::registry_contract(|| (MyRegistry::empty(), dir_a(), dir_b()));
```

## Test

The memory registry passes the contract, and so does `FsRegistry` in [`workroom-fs`](../workroom-fs/README.md).
