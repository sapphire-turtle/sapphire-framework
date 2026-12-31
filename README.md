# sapphire-framework

The foundation of the sapphire ecosystem: a local-first, file-based workspace framework
made for human-agent collaboration — indexing, search and sync over plain-text files,
with remote / WASM backends. Formerly published as `sapphire-workspace`; the reusable
crates now live here under the `sapphire-framework-*` prefix.

The `sapphire-framework-workspace` crate ties `sapphire-framework-retrieve`
(full-text + vector search) into a single, ergonomic API over file-based
documents. Concurrent editing is handled by the central remote server
(`sapphire-framework-remote-*`), not by local auto-sync; git is used manually.

## Features

| Feature flag | What it enables | Default |
|---|---|---|
| `redb-store` | redb records + tantivy full-text index + brute-force vectors | yes |

## Quick start

```toml
[dependencies]
sapphire-workspace = "0.10"
```

### Initialise a workspace

```rust
use std::path::Path;
use sapphire_workspace::{AppContext, Workspace};

let ctx = AppContext::new("my-app");

// Open a known root that holds a `.my-app` marker directory.
let ws = Workspace::from_root(ctx, Path::new("/path/to/workspace"))?;
println!("root: {}", ws.root.display());
println!("uuid: {}", ws.uuid);
println!("cache: {}", ws.ctx.cache_dir().display());
```

### Open and index

```rust
use std::path::Path;
use sapphire_workspace::{AppContext, Workspace, WorkspaceState};

let ctx = AppContext::new("my-app");
let ws = Workspace::from_root(ctx, Path::new("/path/to/workspace"))?;
let state = WorkspaceState::open(ws)?;

// Re-index every indexable file in the workspace, regardless of mtime. The set of
// extensions is the indexer's own list — `is_indexable_path` in `indexer.rs`: the
// markdown family, JSONL, TOML and images — not a fixed set of three. For the
// incremental refresh that re-indexes only files whose mtime or size changed,
// use `state.sync_retrieve()`.
let (upserted, removed) = state.sync_full()?;
println!("{upserted} upserted, {removed} removed");
```

### Full-text search

```rust
let results = state.retrieve_db().search("my query", 10)?;
for r in results {
    println!("{}: {}", r.path, r.score);
}
```

### Read files

```rust
use std::path::Path;

// Read a whole file
let content = state.read_file(Path::new("notes/hello.md"))?;

// Read lines 10–20 (1-indexed, inclusive)
let excerpt = state.read_file_range(Path::new("notes/hello.md"), 10, Some(20))?;

// List a directory
for (path, is_dir) in state.list_dir(Path::new("notes"))? {
    println!("{} {}", if is_dir { "d" } else { "-" }, path.display());
}
```

### Write / delete files (index updated automatically)

```rust
use std::path::Path;

state.write_file(Path::new("notes/hello.md"), "# Hello\n\nworld")?;
state.delete_file(Path::new("notes/old.md"))?;
```

## Workspace marker

A workspace root is a directory holding a `.{app_name}` marker directory.
The server serves exactly one workspace, so a client never discovers one by
walking up from its current directory (`Workspace::find` / `find_from` are
deprecated); open the root with `Workspace::from_root`.  Where nobody names
a place for it — `workspace init` / `select` without a directory, the GUI's
"Create a workspace", a phone — the workspace goes in the app's data directory,
`<data-dir>/workspaces/default` (`AppContext::default_workspace_dir`, or
`sapphire_workspace::default_workspace_dir(app_name)` without a context).  Pass an `AppContext` to every construction
method to set the `app_name` so that marker directories and XDG caches
use the host application's namespace.  Initialise the context once at
startup with `init(AppKind::…)`; it resolves the cache / data / config
directories to `<platform-root>/<app-name>/` (first writer wins) and applies the
one-shot directory migrations. On Windows the three platform roots are one,
`%LOCALAPPDATA%` (corundum-framework-platform 0.4), so the cache keeps to
`<app-name>\cache\` there; a directory from an earlier version is moved out of
Roaming (`%APPDATA%`) at the first start:

```rust
use sapphire_workspace::{AppContext, AppKind};

let ctx = AppContext::new("sapphire-journal");
ctx.init(AppKind::Server);
// marker: {root}/.sapphire-journal/
// cache:  $XDG_CACHE_HOME/sapphire-journal/{uuid}/
//         %LOCALAPPDATA%\sapphire-journal\cache\{uuid}\ on Windows
```

## Stable workspace UUID

Each workspace directory has a stable [UUIDv8] identifier derived from the
MD5 hash of its canonicalised path.  The UUID is never stored on disk; it is
recomputed on every call to `Workspace::uuid()` or the standalone `path_uuid()`
function.

```rust
println!("{}", sapphire_workspace::path_uuid(Path::new("/my/workspace")));
```

## Configuration

Place `config.toml` inside the marker directory
(`.sapphire-workspace/config.toml`):

```toml
[retrieve]
db = "redb"   # "none" | "redb"
```

Embedding is not configured here: the bridge embeds (`[embed]` of the bridge's `config.toml`; see `sapphire-bridge config`), and
`WorkspaceState::load_embedder()` asks it. Without a bridge that embeds, search is FTS only.

Environment variable overrides:

| Variable | Values |
|---|---|
| `SAPPHIRE_WORKSPACE_RETRIEVE_DB` | `none` / `redb` |

## Supported file types

The indexer walks the workspace root (hidden directories are skipped) and
processes:

| Extension | Indexing |
|---|---|
| `md`, `markdown`, `txt`, `rst`, `org` | Indexed as one document per file |
| `toml` | Indexed as one document per file |
| `jsonl` | Indexed as one document per file |

## License

Licensed under either of [MIT](../LICENSE-MIT) or [Apache-2.0](../LICENSE-APACHE) at your option.

[`sapphire-retrieve`]: ../sapphire-retrieve
[UUIDv8]: https://www.rfc-editor.org/rfc/rfc9562#name-uuid-version-8
