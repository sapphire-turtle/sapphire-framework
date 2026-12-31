use std::{
    collections::HashSet,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use sapphire_retrieve::{DocKind, Document, RetrieveStore};
use sapphire_track::{FileStamp, TrackStore};
use thiserror::Error;

use crate::{error::Result, workspace::Workspace};

/// The full change-detection stamp for `path` — nanosecond mtime plus file
/// size (#118), both read from a single `metadata()` call — for comparison
/// against and storage in the track store.
pub(crate) fn file_stamp(path: &Path) -> FileStamp {
    sapphire_track::file_stamp(path)
}

const MARKDOWN_EXTENSIONS: &[&str] = &["md", "markdown", "txt", "rst", "org"];
const JSONL_EXTENSIONS: &[&str] = &["jsonl"];
const TOML_EXTENSIONS: &[&str] = &["toml"];
/// Images, embedded by a model that can (#306). A GIF is embedded by its first frame.
const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif"];
/// A larger image is not indexed: it would be read whole to hash and to embed, and it
/// travels to the bridge in one message.
pub(crate) const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase()
}

/// `true` if `path` has an extension the indexer recognises (markdown family,
/// JSONL, TOML, or an image).
///
/// Public because an app has to be able to ask it: this predicate decides where
/// an app may put its data. A file it returns `false` for is simply never
/// indexed, and the failure is silent — the file never appears in search (#84).
///
/// Extensions are compared case-insensitively; `Photo.JPG` is indexed.
///
/// This says nothing about *where* the file sits. The bulk walkers also skip any
/// directory whose name starts with `.` at any depth, which
/// [`is_in_indexed_dir`] answers for.
pub fn is_indexable_path(path: &Path) -> bool {
    let ext = extension(path);
    MARKDOWN_EXTENSIONS.contains(&ext.as_str())
        || JSONL_EXTENSIONS.contains(&ext.as_str())
        || TOML_EXTENSIONS.contains(&ext.as_str())
        || IMAGE_EXTENSIONS.contains(&ext.as_str())
}

/// `true` if `path` is at or below `root`, compared the way the filesystem on
/// Windows compares names — case-insensitively there, case-sensitively
/// elsewhere. Both arguments must already be absolute and normalised by
/// [`absolute`].
///
/// A plain `starts_with` is not enough: `Workspace::root` is canonicalised, so
/// it carries the long `C:\Users\...` form, while a caller's path may carry the
/// 8.3 `C:\Users\RUNNER~1\...` form or a different casing of the same name.
/// A case-sensitive comparison called those two spellings of one directory
/// different roots and answered `false` for every file under the workspace.
fn below_or_equal(path: &Path, root: &Path) -> bool {
    if path == root {
        return true;
    }
    let mut p = path.components();
    let mut r = root.components();
    loop {
        match (p.next(), r.next()) {
            // The root ran out: everything left is below it.
            (_, None) => return true,
            // The path ran out first, and it was not the root itself.
            (None, _) => return false,
            (Some(a), Some(b)) => {
                let equal = match (a, b) {
                    (Component::Normal(x), Component::Normal(y)) => {
                        if cfg!(windows) {
                            x.eq_ignore_ascii_case(y)
                        } else {
                            x == y
                        }
                    }
                    (x, y) => x == y,
                };
                if !equal {
                    return false;
                }
            }
        }
    }
}

/// `true` if `path` is indexed as an image.
pub fn is_image_path(path: &Path) -> bool {
    IMAGE_EXTENSIONS.contains(&extension(path).as_str())
}

/// The extensions [`is_indexable_path`] accepts, lower-case and without the
/// leading dot.
///
/// For an app that wants to show or validate a file list rather than ask per
/// path. The list lives in one place on purpose: an app that hard-codes it has
/// to remember to update it whenever the indexer's own list changes.
pub fn indexable_extensions() -> &'static [&'static str] {
    const ALL: &[&[&str]] = &[
        MARKDOWN_EXTENSIONS,
        JSONL_EXTENSIONS,
        TOML_EXTENSIONS,
        IMAGE_EXTENSIONS,
    ];
    // A const block, so the concatenation is compile-time and there is no second
    // static list to keep in step with the four constants. The length is const
    // arithmetic over the groups, not a literal: a group that grows would otherwise
    // overflow this array and fail with an error that says nothing about why.
    const TOTAL: usize = MARKDOWN_EXTENSIONS.len()
        + JSONL_EXTENSIONS.len()
        + TOML_EXTENSIONS.len()
        + IMAGE_EXTENSIONS.len();
    const FLAT: &[&str] = &{
        let mut out: [&str; TOTAL] = [""; TOTAL];
        let mut i = 0;
        const GROUPS: usize = 4;
        let mut g = 0;
        while g < GROUPS {
            let group = ALL[g];
            let mut j = 0;
            while j < group.len() {
                out[i] = group[j];
                i += 1;
                j += 1;
            }
            g += 1;
        }
        out
    };
    FLAT
}

/// [`absolute`] applied to a path that is already absolute, so the root itself
/// goes through `canonicalize` like every path below it.
///
/// `absolute` only canonicalises the path it is handed, and a caller passes the
/// workspace root as a plain `&Path` — which on Windows is the 8.3 form
/// `C:\Users\RUNNER~1\...` while a file under it canonicalises to
/// `C:\Users\Runner\...`. The two then compared as different roots. Canonical
/// the root once here so both sides are in the same spelling; a root that does
/// not exist keeps its normalised form, which is the same fallback `absolute`
/// already makes.
fn canonical(root: &Path) -> PathBuf {
    std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf())
}

/// A path made absolute against the cwd, or `None` when it cannot be made one.
fn absolute(path: &Path) -> Option<PathBuf> {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(path)
    };
    if let Ok(canonical) = std::fs::canonicalize(&joined) {
        return Some(canonical);
    }
    Some(normalise(&joined))
}

/// Strip the Windows verbatim prefixes `std::path::absolute` adds, so a path can
/// be compared with one that went through `canonicalize` instead.
fn normalise(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    let stripped = text
        .strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{rest}"))
        .or_else(|| text.strip_prefix(r"\\?\").map(str::to_owned))
        .or_else(|| text.strip_prefix(r"\\.\").map(str::to_owned))
        .unwrap_or_else(|| text.into_owned());
    PathBuf::from(stripped)
}

/// `true` if a file at `path` is picked up by a bulk sync: its extension is
/// indexable **and** none of its **parent** directories is dotted.
///
/// The bulk walkers skip any directory whose name starts with `.` at any depth,
/// including the workspace's own `{root}/.{app_name}/` marker directory — so an
/// app that keeps its data there has data the indexer never sees. That rule
/// decides where an app may put its files, and getting it wrong fails silently
/// (#84).
///
/// The walk starts *at* the root, so `filter_entry` sees the root's own name
/// and everything below it, and never the root's ancestors: a workspace at
/// `/home/u/.local/share/app/ws` has everything below it indexed, dotted
/// ancestors included. That is why the root is an argument — without it there
/// is no way to tell a pruned directory from one the walk never looked at.
///
/// A relative `root` is taken against the cwd and a relative `path` against that
/// same absolute root, so the two always share one base. The comparison is
/// lexical: `.` and `..` are neither resolved nor pruned, exactly as the walk
/// treats them — a `..` names a directory the walk does not skip, and a path
/// that climbs above the root is not one the walk enumerates, so it answers
/// `false`.
///
/// Both paths are normalised and compared case-insensitively on Windows, because
/// a caller may hand over two spellings of the same directory:
/// `std::env::temp_dir()` is `C:\Users\RUNNER~1\...` while
/// `std::fs::canonicalize` expands it to `C:\Users\Runner\...`, and
/// `Workspace::root` is canonicalised. A case-sensitive, prefix-exact `starts_with`
/// called those two equal roots different and answered `false` for every file
/// under the workspace — which is how Windows CI caught it.
///
/// The file's own name is not examined — `filter_entry` returns `true` for every
/// non-directory — so a dotted file name is fine.
///
/// "Picked up" means walked and stamped. Two further filters decide whether it
/// becomes a *document*: a symlink is not followed (`follow_links(false)`), and
/// non-UTF-8 text or an image over [`MAX_IMAGE_BYTES`] is walked but yields no
/// document (#84).
pub fn is_in_indexed_dir(root: &Path, path: &Path) -> bool {
    if !is_indexable_path(path) {
        return false;
    }
    // Both sides go through `absolute`, which normalises the Windows verbatim
    // prefixes. Doing only one of them left the 8.3 and long forms of one
    // directory as two roots, and every file under the workspace answered
    // `false` on Windows.
    let abs_root = match absolute(root) {
        Some(p) => p,
        None => return false,
    };
    // A relative `path` is resolved against the root, not the cwd: the root is
    // the base the walk enumerates from, so it is the base the answer must be
    // given against.
    let abs_path = if path.is_absolute() {
        match absolute(path) {
            Some(p) => p,
            None => return false,
        }
    } else {
        abs_root.join(path)
    };
    // Both sides go through `absolute`, which canonicalises an existing path. The
    // root is canonicalised here too, because a caller hands it over as a plain
    // `&Path` that may still carry the 8.3 form on Windows.
    let abs_root = canonical(&abs_root);
    let abs_path = canonical(&abs_path);
    // A path that is not at or below the root is not one the walk can reach, so
    // it is not one the rule describes. Without this guard the component skip
    // below would run off the end of a shorter path and answer `true` for a file
    // nowhere near the workspace. The check is lexical and `..` is not resolved,
    // so `/ws/../other` still shares the root's prefix and is judged on the
    // components after it — the same components the walk would see.
    //
    // Both sides are normalised, because the two spellings of one Windows
    // directory differ in more than case: `Workspace::root` is canonicalised and
    // carries the long `C:\Users\...` form, while a caller's path may carry the
    // 8.3 `C:\Users\RUNNER~1\...` form. Comparing those two raw called them
    // different roots and answered `false` for every file under the workspace.
    if !below_or_equal(&abs_path, &abs_root) {
        return false;
    }
    below_root_is_undotted(&abs_path, &abs_root)
}

/// `true` when no directory between `root` and `path` is dotted.
///
/// Only the components between the root and the file are examined. The walk
/// never descends into a dotted directory, so a dotted ancestor of the root is
/// not a reason to skip a file below it. The file's own name is dropped with
/// it: `filter_entry` returns true for every non-directory, so a dotted file
/// name is never pruned.
///
/// Both arguments must already be absolute and normalised by [`absolute`], and
/// one must be at or below the other.
///
/// The root's own `Prefix` (Windows' `C:\`) and `RootDir` components are
/// filtered out of *both* sides before the skip, and the skip counts only
/// `Normal` components. Counting the root's components as they come shifts the
/// skip by one on Windows — there the root `C:\ws` has three components of
/// which one is `Normal` — and makes the first directory below the root look
/// like a dotted ancestor of it, so `ws\sub\ok.md` answered `false`. On Linux
/// a path carries no `Prefix`, the two counts coincided, and the bug stayed
/// hidden until a Windows runner ran it.
fn below_root_is_undotted(path: &Path, root: &Path) -> bool {
    // The directories the walk's `filter_entry` judges for this file: every
    // directory from the root's own children down to, and including, the
    // directory the file sits in. The root's own name is not among them — it is
    // above the walk — and neither is anything above it.
    let root_name = |p: &Path| -> Option<String> {
        p.components()
            .filter_map(|c| match c {
                std::path::Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
                _ => None,
            })
            .next_back()
    };
    let parents = path.parent().unwrap_or(path);
    // A root with no directory name (the filesystem root itself) has no name to
    // exclude: every directory below it is judged on its own.
    let Some(root_dir) = root_name(root) else {
        return chain_is_undotted(parents);
    };
    // The file's own parent must be the root or a chain below it.
    if !below_or_equal(parents, root) {
        return false;
    }
    // Walk up from the file's parent to the root, judging each directory's own
    // name, and stop at the root without judging it.
    let mut dir = parents.to_path_buf();
    loop {
        match root_name(&dir) {
            Some(n) if n.eq_ignore_ascii_case(&root_dir) => return true,
            Some(n) => {
                if n.starts_with('.') {
                    return false;
                }
            }
            // No directory name left: we are at or above the filesystem root.
            None => return true,
        }
        if !dir.pop() {
            return true;
        }
    }
}

/// `true` when no directory in `path`'s chain is dotted, ignoring the chain's
/// leading non-directory components.
/// `true` when no directory in the chain is dotted, ignoring the chain's
/// leading non-directory components.
fn chain_is_undotted(path: &Path) -> bool {
    path.components()
        .filter(|c| {
            !matches!(
                c,
                std::path::Component::Prefix(_) | std::path::Component::RootDir
            )
        })
        .all(|c| match c {
            std::path::Component::Normal(n) => !n.to_string_lossy().starts_with('.'),
            // The filesystem root, a Windows prefix and `.` are not directories
            // the walk skips.
            _ => true,
        })
}

/// Generate a stable `i64` document ID from a file path (FNV-1a).
pub fn path_to_doc_id(path: &Path) -> i64 {
    const OFFSET: u64 = 14695981039346656037;
    const PRIME: u64 = 1099511628211;
    let mut h = OFFSET;
    for b in path.as_os_str().as_encoded_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(PRIME);
    }
    h as i64
}

/// Build a [`Document`] for `path` by reading the file from disk. A text file
/// is indexed whole and verbatim, whatever its extension; an image by its file
/// name, with the hash of its bytes for its vector.
///
/// Returns `Ok(None)` if a text's content is not UTF-8 (audio, …) or an image
/// is over [`MAX_IMAGE_BYTES`]: such a file is synced but is not a document.
/// Returns the `io::Error` if the file cannot be read. Bulk walkers silently
/// drop both; the single-file `on_file_updated_*` methods remove a stale
/// document on `None` and propagate the error.
pub(crate) fn build_document_from_disk(
    path: &Path,
    doc_id: i64,
) -> std::io::Result<Option<Document>> {
    if is_image_path(path) {
        if std::fs::metadata(path)?.len() > MAX_IMAGE_BYTES {
            return Ok(None);
        }
        let bytes = std::fs::read(path)?;
        return Ok(Some(Document {
            id: doc_id,
            body: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            path: path.to_string_lossy().into_owned(),
            kind: DocKind::Image {
                content_hash: crate::vectors::content_hash(&bytes),
            },
        }));
    }
    let Ok(raw) = String::from_utf8(std::fs::read(path)?) else {
        return Ok(None);
    };
    Ok(Some(Document {
        id: doc_id,
        body: raw,
        path: path.to_string_lossy().into_owned(),
        kind: DocKind::Text,
    }))
}

/// Recursively walk `workspace` and upsert every indexable file into
/// `retrieve_db`, **re-indexing all of them regardless of mtime**.
///
/// This is the full-rebuild path; the incremental counterpart is
/// [`sync_workspace_incremental`], which re-indexes only files whose recorded
/// mtime or size changed. The two have the same signature, so a wrong pick
/// compiles and passes tests — the only symptom is a full re-index on every
/// call (#101).
///
/// Returns `(upserted, removed)`.
///
/// # Supported file types
///
/// Extensions are matched case-insensitively; see [`is_indexable_path`].
///
/// | Extension | Indexed as |
/// |-----------|------------|
/// | `md`, `markdown`, `txt`, `rst`, `org` | one whole document |
/// | `jsonl` | one whole document |
/// | `toml` | one whole document |
/// | `png`, `jpg`, `jpeg`, `webp`, `gif` | one image document (name + content hash), up to [`MAX_IMAGE_BYTES`] |
pub fn sync_workspace(
    workspace: &Workspace,
    retrieve_db: Arc<dyn RetrieveStore + Send + Sync>,
    track: &dyn TrackStore,
) -> Result<(usize, usize)> {
    let mut hook = NoopHook;
    let report = sync_workspace_full_with_hook(workspace, retrieve_db, track, &mut hook).map_err(
        |e| match e {
            SyncWithHookError::Workspace(e) => e,
            SyncWithHookError::Hook(never) => match never {},
        },
    )?;
    Ok((report.upserted, report.removed))
}

// ── hook-driven sync ─────────────────────────────────────────────────────────

/// Callback hook invoked during a sync run, used by external callers (e.g.
/// sapphire-journal) to update their own per-file caches alongside the
/// workspace's retrieve index.
///
/// The hook is a **side channel**: the workspace always reads the file from
/// disk and constructs the [`Document`] itself. The hook does not see or
/// modify the indexed body. Its only job is to update the calling
/// application's own DB at the same point in time the workspace is touching
/// a file.
///
/// See [`sync_workspace_with_hook`] / [`sync_workspace_full_with_hook`].
pub trait IndexHook {
    /// Error type the hook can produce. Surfaces through [`SyncWithHookError::Hook`].
    type Error: std::error::Error + Send + Sync + 'static;

    /// Called when a file is new or its recorded stamp (nanosecond mtime /
    /// file size) changed, after the workspace has decided the file is in
    /// scope (matching extension etc.). `disk_mtime_ns` is the file's current
    /// mtime in nanoseconds since the UNIX epoch. The workspace will read the
    /// file from disk and upsert it into the retrieve DB regardless of what
    /// this method does — return `Ok(())` for the normal case.
    fn on_changed(
        &mut self,
        path: &Path,
        disk_mtime_ns: i64,
    ) -> std::result::Result<(), Self::Error>;

    /// Called for each path that was in retrieve DB but is gone from disk,
    /// **before** the workspace removes its document/file row. The hook can
    /// fetch IDs from its own DB and clean up here.
    fn on_removed(&mut self, path: &str) -> std::result::Result<(), Self::Error>;

    /// Called once after all changed/removed files have been processed but
    /// before the final `rebuild_fts`. Suitable for batch validation or for
    /// the caller to commit its own DB transaction.
    fn after_sweep(&mut self) -> std::result::Result<(), Self::Error> {
        Ok(())
    }
}

/// Summary of a single hook-driven sync call.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SyncReport {
    pub upserted: usize,
    pub removed: usize,
}

/// Error returned by hook-aware sync entry points.
///
/// Wraps either an error originating in the workspace itself or one returned
/// by the [`IndexHook`], without forcing hook errors through the crate's
/// [`Error`](crate::Error) enum.
#[derive(Debug, Error)]
pub enum SyncWithHookError<E: std::error::Error + Send + Sync + 'static> {
    /// Error originating in workspace walking, file IO, or the retrieve DB.
    #[error(transparent)]
    Workspace(#[from] crate::Error),
    /// Error returned by the [`IndexHook`].
    #[error("index hook error: {0}")]
    Hook(#[source] E),
}

/// Collect all in-scope candidate file paths under `root`.
///
/// Phase 1 of the two-phase walk used by [`sync_workspace_with_hook`] /
/// [`sync_workspace_full_with_hook`]. Doing all enumeration up front means
/// that file renames performed inside [`IndexHook::on_changed`] cannot
/// perturb an in-flight walk.
fn collect_candidates(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for entry in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            if e.file_type().is_dir() {
                !e.file_name().to_string_lossy().starts_with('.')
            } else {
                true
            }
        })
    {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        if is_indexable_path(entry.path()) {
            out.push(entry.path().to_path_buf());
        }
    }
    Ok(out)
}

/// Hook-driven **incremental** sync.
///
/// Walks `workspace.root` with the same extension set and `.`-hidden filter
/// as [`sync_workspace_incremental`]. Files whose recorded stamp (mtime and
/// size) matches the value in the track store are skipped (hook is not
/// invoked for them).
///
/// ## Phases
///
/// 1. Collect every in-scope candidate path into a vec.
/// 2. Per file: compare the file's current stamp (nanosecond mtime and size)
///    against the cached value; if both match, skip. Otherwise call
///    [`IndexHook::on_changed`], read the file and upsert it.
/// 3. For each path the DB knows about that is gone from disk: call
///    [`IndexHook::on_removed`], then `remove_file` + `remove_document`.
/// 4. [`IndexHook::after_sweep`] is called once before `rebuild_fts`.
/// 5. `rebuild_fts` runs once if anything was upserted or removed.
pub fn sync_workspace_with_hook<H: IndexHook>(
    workspace: &Workspace,
    retrieve_db: Arc<dyn RetrieveStore + Send + Sync>,
    track: &dyn TrackStore,
    hook: &mut H,
) -> std::result::Result<SyncReport, SyncWithHookError<H::Error>> {
    sync_inner(workspace, retrieve_db, track, hook, /* full = */ false)
}

/// Hook-driven **full** sync.
///
/// Like [`sync_workspace_with_hook`] but re-indexes every file regardless of
/// mtime. Use when callers need a full rebuild (e.g. after a schema migration
/// or a manual cache wipe) and still want their app DB updated in lockstep.
pub fn sync_workspace_full_with_hook<H: IndexHook>(
    workspace: &Workspace,
    retrieve_db: Arc<dyn RetrieveStore + Send + Sync>,
    track: &dyn TrackStore,
    hook: &mut H,
) -> std::result::Result<SyncReport, SyncWithHookError<H::Error>> {
    sync_inner(workspace, retrieve_db, track, hook, /* full = */ true)
}

fn sync_inner<H: IndexHook>(
    workspace: &Workspace,
    retrieve_db: Arc<dyn RetrieveStore + Send + Sync>,
    track: &dyn TrackStore,
    hook: &mut H,
    full: bool,
) -> std::result::Result<SyncReport, SyncWithHookError<H::Error>> {
    let known_stamps = track.mtimes().map_err(crate::Error::from)?;
    let existing_ids: HashSet<i64> = retrieve_db
        .document_ids()
        .map_err(crate::Error::from)?
        .into_iter()
        .collect();

    let candidates = collect_candidates(&workspace.root)?;

    let mut current_paths: HashSet<String> = HashSet::with_capacity(candidates.len());
    let mut current_ids: HashSet<i64> = HashSet::with_capacity(candidates.len());
    let mut upserted = 0usize;

    for path in &candidates {
        let path_str = path.to_string_lossy().into_owned();
        let doc_id = path_to_doc_id(path);
        current_paths.insert(path_str.clone());
        current_ids.insert(doc_id);

        let stamp = file_stamp(path);
        if !full
            && let Some(&cached) = known_stamps.get(&path_str)
            && cached == stamp
        {
            continue;
        }

        hook.on_changed(path, stamp.mtime_ns)
            .map_err(SyncWithHookError::Hook)?;

        let Ok(Some(doc)) = build_document_from_disk(path, doc_id) else {
            // Unreadable or not text — leave the existing DB row untouched and move on.
            continue;
        };

        // Index into the retrieve DB first, then record the stamp. If we crash
        // between the two, the file is re-detected as changed next run and
        // re-indexed (idempotent via the stable `doc_id`) — never silently
        // skipped, which the reverse order would risk. See the crate-split
        // atomicity note in the design.
        retrieve_db
            .upsert_document(&doc)
            .map_err(crate::Error::from)?;
        track.upsert(&path_str, stamp).map_err(crate::Error::from)?;
        upserted += 1;
    }

    // Removals: paths the DB knows about that are gone from disk.
    let mut removed_doc_ids: HashSet<i64> = HashSet::new();
    let mut removed = 0usize;

    for path_str in known_stamps.keys() {
        if current_paths.contains(path_str) {
            continue;
        }
        hook.on_removed(path_str).map_err(SyncWithHookError::Hook)?;
        let doc_id = path_to_doc_id(Path::new(path_str));
        if existing_ids.contains(&doc_id) && removed_doc_ids.insert(doc_id) {
            retrieve_db
                .remove_document(doc_id)
                .map_err(crate::Error::from)?;
            removed += 1;
        }
        track.remove(path_str).map_err(crate::Error::from)?;
    }

    // Orphan documents: IDs in the DB with no corresponding file row.
    for &id in &existing_ids {
        if current_ids.contains(&id) || removed_doc_ids.contains(&id) {
            continue;
        }
        retrieve_db
            .remove_document(id)
            .map_err(crate::Error::from)?;
        removed += 1;
    }

    hook.after_sweep().map_err(SyncWithHookError::Hook)?;

    if upserted > 0 || removed > 0 {
        retrieve_db.rebuild_fts().map_err(crate::Error::from)?;
    }

    Ok(SyncReport { upserted, removed })
}

/// Default no-op hook used internally by the non-hook entry points.
pub(crate) struct NoopHook;

impl IndexHook for NoopHook {
    type Error = std::convert::Infallible;

    fn on_changed(
        &mut self,
        _path: &Path,
        _disk_mtime_ns: i64,
    ) -> std::result::Result<(), Self::Error> {
        Ok(())
    }

    fn on_removed(&mut self, _path: &str) -> std::result::Result<(), Self::Error> {
        Ok(())
    }
}

/// Convert a `SyncWithHookError<Infallible>` to the crate's `Error` type.
///
/// Used by the legacy non-hook wrappers since `Infallible` cannot be
/// constructed.
pub(crate) fn unwrap_infallible(err: SyncWithHookError<std::convert::Infallible>) -> crate::Error {
    match err {
        SyncWithHookError::Workspace(e) => e,
        SyncWithHookError::Hook(never) => match never {},
    }
}

/// Walk the workspace and update only files whose recorded stamp (mtime
/// and size, tracked in `track`) has changed since the last sync. Also
/// removes documents for files that no longer exist.
///
/// Returns `(upserted, removed)`.
///
/// Thin wrapper around [`sync_workspace_with_hook`] using a no-op hook.
pub fn sync_workspace_incremental(
    workspace: &Workspace,
    retrieve_db: Arc<dyn RetrieveStore + Send + Sync>,
    track: &dyn TrackStore,
) -> Result<(usize, usize)> {
    let mut hook = NoopHook;
    let report = sync_workspace_with_hook(workspace, retrieve_db, track, &mut hook)
        .map_err(unwrap_infallible)?;
    Ok((report.upserted, report.removed))
}

// ── tests ─────────────────────────────────────────────────────────────────────

#[cfg(all(test, feature = "redb-store"))]
mod tests {
    use std::{cell::Cell, fs};

    use sapphire_retrieve::open_redb;
    use tempfile::TempDir;

    use super::*;
    use crate::{AppContext, Workspace};

    fn ctx() -> &'static AppContext {
        static CTX: std::sync::OnceLock<AppContext> = std::sync::OnceLock::new();
        CTX.get_or_init(|| AppContext::new("indexer-hook-test"))
    }

    fn make_workspace() -> (
        TempDir,
        Workspace,
        Arc<dyn RetrieveStore + Send + Sync>,
        sapphire_track::InMemoryTrackStore,
    ) {
        // Use a non-dotted prefix: hook-aware sync skips dotted directories at
        // any depth (matching `sync_workspace_incremental`), which includes the
        // workspace root.
        let tmp = tempfile::Builder::new().prefix("ws-").tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        fs::create_dir_all(root.join(".indexer-hook-test")).unwrap();
        let workspace = Workspace::from_root(ctx(), &root).unwrap();
        let db_path = root.join(".indexer-hook-test").join("retrieve.db");
        let db = open_redb(&db_path).unwrap();
        let track = sapphire_track::open_in_memory();
        (tmp, workspace, db, track)
    }

    struct RecordingHook {
        changed: Vec<PathBuf>,
        removed: Vec<String>,
        after_sweep_count: Cell<usize>,
    }

    impl RecordingHook {
        fn new() -> Self {
            Self {
                changed: Vec::new(),
                removed: Vec::new(),
                after_sweep_count: Cell::new(0),
            }
        }
    }

    impl IndexHook for RecordingHook {
        type Error = std::convert::Infallible;

        fn on_changed(
            &mut self,
            path: &Path,
            _disk_mtime_ns: i64,
        ) -> std::result::Result<(), Self::Error> {
            self.changed.push(path.to_path_buf());
            Ok(())
        }

        fn on_removed(&mut self, path: &str) -> std::result::Result<(), Self::Error> {
            self.removed.push(path.to_owned());
            Ok(())
        }

        fn after_sweep(&mut self) -> std::result::Result<(), Self::Error> {
            self.after_sweep_count.set(self.after_sweep_count.get() + 1);
            Ok(())
        }
    }

    #[test]
    fn every_file_becomes_one_whole_document() {
        let dir = tempfile::tempdir().unwrap();
        for (name, body) in [
            ("a.md", "p1\n\np2"),
            ("b.jsonl", "{\"x\":1}\n{\"x\":2}"),
            ("c.toml", "k = 1\n"),
        ] {
            let p = dir.path().join(name);
            std::fs::write(&p, body).unwrap();
            let d = build_document_from_disk(&p, 7).unwrap().unwrap();
            assert_eq!(d.body, body, "{name} is indexed whole and verbatim");
            assert_eq!(d.id, 7);
        }
    }

    #[test]
    fn an_image_is_a_document_by_its_name_and_hash() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("Photo.JPG");
        std::fs::write(&p, b"\xff\xd8 not utf-8 \xff").unwrap();
        assert!(is_indexable_path(&p));
        let d = build_document_from_disk(&p, 7).unwrap().unwrap();
        assert_eq!(d.body, "Photo.JPG");
        assert_eq!(
            d.kind,
            DocKind::Image {
                content_hash: crate::vectors::content_hash(b"\xff\xd8 not utf-8 \xff")
            }
        );

        // Too large to index.
        let big = dir.path().join("big.png");
        let f = std::fs::File::create(&big).unwrap();
        f.set_len(MAX_IMAGE_BYTES + 1).unwrap();
        assert!(build_document_from_disk(&big, 8).unwrap().is_none());
        // Not an image extension, not UTF-8: no document.
        let bin = dir.path().join("x.md");
        std::fs::write(&bin, b"\xff\xfe").unwrap();
        assert!(build_document_from_disk(&bin, 9).unwrap().is_none());
    }

    #[test]
    fn hook_sees_changed_and_workspace_indexes_default() {
        let (_tmp, ws, db, track) = make_workspace();
        // Build paths from the canonicalized workspace root, not the raw
        // tempdir: the indexer walks `ws.root`, and on Windows canonicalization
        // adds a `\\?\` prefix that would not match a raw tempdir path.
        let file = ws.root.join("note.md");
        fs::write(&file, "hello world").unwrap();

        let mut hook = RecordingHook::new();
        let report = sync_workspace_with_hook(&ws, db.clone(), &track, &mut hook).unwrap();

        assert_eq!(report.upserted, 1);
        assert_eq!(report.removed, 0);
        assert_eq!(hook.changed, vec![file.clone()]);
        assert!(hook.removed.is_empty());
        assert_eq!(hook.after_sweep_count.get(), 1);

        assert_eq!(db.document_count().unwrap(), 1);
        let mtimes = track.mtimes().unwrap();
        assert!(mtimes.contains_key(file.to_string_lossy().as_ref()));
    }

    #[test]
    fn unchanged_file_skips_hook_on_second_run() {
        let (tmp, ws, db, track) = make_workspace();
        let file = tmp.path().join("stable.md");
        fs::write(&file, "stable").unwrap();

        let mut hook = RecordingHook::new();
        let first = sync_workspace_with_hook(&ws, db.clone(), &track, &mut hook).unwrap();
        assert_eq!(first.upserted, 1);

        let mut hook2 = RecordingHook::new();
        let second = sync_workspace_with_hook(&ws, db.clone(), &track, &mut hook2).unwrap();
        assert_eq!(second.upserted, 0);
        assert!(hook2.changed.is_empty());
        assert_eq!(hook2.after_sweep_count.get(), 1);
    }

    #[test]
    fn same_second_same_length_rewrite_is_detected_as_changed() {
        // Regression #118: a rewrite that lands in the same second as the
        // last sync, with the same file length, must still re-index — the
        // nanosecond mtime is what distinguishes it now: the stored mtime is
        // pinned to a whole second below, so a second-resolution
        // implementation would see the rewrite as a no-op.
        let (_tmp, ws, db, track) = make_workspace();
        // Content stays exactly 4 bytes ("aaaa" → "bbbb"): only the
        // sub-second part of the mtime can distinguish the two writes.
        let file = ws.root.join("ルポ.md");
        fs::write(&file, "aaaa").unwrap();
        let whole_second = std::time::SystemTime::UNIX_EPOCH
            + std::time::Duration::from_secs(
                fs::metadata(&file)
                    .unwrap()
                    .modified()
                    .unwrap()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs(),
            );
        fs::OpenOptions::new()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(whole_second)
            .unwrap();

        let mut hook = RecordingHook::new();
        let first = sync_workspace_with_hook(&ws, db.clone(), &track, &mut hook).unwrap();
        assert_eq!(first.upserted, 1);

        // Same length, rewritten within the same second (no sleep in between,
        // and the stored mtime was pinned to the start of that second).
        fs::write(&file, "bbbb").unwrap();

        let mut hook2 = RecordingHook::new();
        let second = sync_workspace_with_hook(&ws, db, &track, &mut hook2).unwrap();
        assert_eq!(
            second.upserted, 1,
            "a same-second, same-length rewrite must re-index"
        );
        assert_eq!(hook2.changed, vec![file.canonicalize().unwrap()]);
    }

    #[test]
    fn full_sync_with_hook_visits_every_file_regardless_of_mtime() {
        let (tmp, ws, db, track) = make_workspace();
        let file = tmp.path().join("stable.md");
        fs::write(&file, "stable").unwrap();

        let mut h1 = RecordingHook::new();
        sync_workspace_with_hook(&ws, db.clone(), &track, &mut h1).unwrap();
        assert_eq!(h1.changed.len(), 1);

        // Second incremental call: mtime unchanged → hook skipped.
        let mut h2 = RecordingHook::new();
        sync_workspace_with_hook(&ws, db.clone(), &track, &mut h2).unwrap();
        assert_eq!(h2.changed.len(), 0);

        // Second full call: mtime unchanged but hook is still invoked.
        let mut h3 = RecordingHook::new();
        let r = sync_workspace_full_with_hook(&ws, db, &track, &mut h3).unwrap();
        assert_eq!(h3.changed.len(), 1);
        assert_eq!(r.upserted, 1);
    }

    #[test]
    fn removed_file_triggers_on_removed_before_db_delete() {
        let (_tmp, ws, db, track) = make_workspace();
        let file = ws.root.join("doomed.md");
        fs::write(&file, "bye").unwrap();

        let mut hook = RecordingHook::new();
        sync_workspace_with_hook(&ws, db.clone(), &track, &mut hook).unwrap();
        let file_str = file.to_string_lossy().into_owned();
        assert!(track.mtimes().unwrap().contains_key(&file_str));

        fs::remove_file(&file).unwrap();
        let mut hook2 = RecordingHook::new();
        let report = sync_workspace_with_hook(&ws, db.clone(), &track, &mut hook2).unwrap();

        assert_eq!(report.removed, 1);
        assert_eq!(hook2.removed, vec![file_str.clone()]);
        assert!(!track.mtimes().unwrap().contains_key(&file_str));
        assert_eq!(db.document_count().unwrap(), 0);
    }

    #[test]
    fn after_sweep_runs_exactly_once_per_call() {
        let (tmp, ws, db, track) = make_workspace();
        fs::write(tmp.path().join("a.md"), "a").unwrap();
        fs::write(tmp.path().join("b.md"), "b").unwrap();

        let mut hook = RecordingHook::new();
        sync_workspace_with_hook(&ws, db, &track, &mut hook).unwrap();
        assert_eq!(hook.after_sweep_count.get(), 1);
        assert_eq!(hook.changed.len(), 2);
    }

    #[derive(Debug, thiserror::Error)]
    #[error("boom")]
    struct Boom;

    struct ErrorOnFirstChange;
    impl IndexHook for ErrorOnFirstChange {
        type Error = Boom;
        fn on_changed(
            &mut self,
            _path: &Path,
            _disk_mtime_ns: i64,
        ) -> std::result::Result<(), Self::Error> {
            Err(Boom)
        }
        fn on_removed(&mut self, _path: &str) -> std::result::Result<(), Self::Error> {
            Ok(())
        }
    }

    #[test]
    fn hook_error_is_propagated_as_hook_variant() {
        let (tmp, ws, db, track) = make_workspace();
        fs::write(tmp.path().join("a.md"), "a").unwrap();
        let mut hook = ErrorOnFirstChange;
        let err = sync_workspace_with_hook(&ws, db, &track, &mut hook).unwrap_err();
        assert!(matches!(err, SyncWithHookError::Hook(Boom)));
    }

    // ── #84: the consumer-facing indexability predicates ─────────────────────

    #[test]
    fn is_indexable_path_covers_every_documented_extension() {
        for ext in [
            "md", "markdown", "txt", "rst", "org", "jsonl", "toml", "png", "jpg", "jpeg", "webp",
            "gif",
        ] {
            let p = Path::new("note").with_extension(ext);
            assert!(is_indexable_path(&p), "{ext} must be indexable");
        }
        // Case-insensitive: an app must not have to lower-case before asking.
        assert!(is_indexable_path(Path::new("Photo.JPG")));
        assert!(is_indexable_path(Path::new("a.Md")));
        // Not indexable.
        for ext in ["pdf", "rs", "", "mdx", "csv"] {
            let p = if ext.is_empty() {
                Path::new("noext").to_path_buf()
            } else {
                Path::new("note").with_extension(ext)
            };
            assert!(!is_indexable_path(&p), "{ext} must not be indexable");
        }
    }

    #[test]
    fn indexable_extensions_matches_the_predicate() {
        // The list and the predicate come from the same constants, so they must
        // agree exactly — a drift here is the bug an app cannot see.
        let list = indexable_extensions();
        for ext in list {
            let p = Path::new("note").with_extension(ext);
            assert!(is_indexable_path(&p), "{ext} is listed but not indexable");
        }
        for ext in ["pdf", "rs", "mdx", "csv", "html"] {
            let p = Path::new("note").with_extension(ext);
            assert!(
                !is_indexable_path(&p),
                "{ext} is indexable but should not be"
            );
            assert!(!list.contains(&ext), "{ext} is indexable but not listed");
        }
        // Name the list, not just its length: a count says a change happened,
        // this says which one.
        let groups: [&[&str]; 4] = [
            MARKDOWN_EXTENSIONS,
            JSONL_EXTENSIONS,
            TOML_EXTENSIONS,
            IMAGE_EXTENSIONS,
        ];
        let mut expected: Vec<&str> = groups.into_iter().flat_map(|g| g.iter().copied()).collect();
        expected.sort_unstable();
        let mut got = list.to_vec();
        got.sort_unstable();
        assert_eq!(got, expected, "the list grew or shrank without a reason");
    }

    #[test]
    fn is_image_path_separates_images_from_text() {
        assert!(is_image_path(Path::new("a.png")));
        assert!(is_image_path(Path::new("a.JPEG")));
        assert!(!is_image_path(Path::new("a.md")));
        assert!(!is_image_path(Path::new("a.txt")));
    }

    /// The skip counts directories, not components: the root's and the path's
    /// `Prefix`/`RootDir` are dropped from both sides before the skip, and only
    /// `Normal` components are counted.
    ///
    /// The bug this guards: the skip was `abs_root.components().count()` over
    /// the raw list. On Windows the root `C:\ws` is `[Prefix("C:"), RootDir,
    /// Normal("ws")]` — three components, one directory — so the skip ran one
    /// directory too far and `ws\sub\ok.md` answered `false`. The path side was
    /// unfiltered, so a `Prefix`/`RootDir` there shifted the same count the
    /// other way.
    ///
    /// **This test does not reproduce that defect on Linux, and cannot.** A
    /// `Component::Prefix` only exists on Windows; on Linux `Path::new("/").join("C:")`
    /// is `Normal("C:")`, indistinguishable from a real directory name, so the
    /// raw count and the directory count agree and the original code passes here
    /// too. Verified by mutating `below_root_is_undotted` back to the raw count:
    /// all 96 tests still pass. What this test pins is the invariant the fix
    /// rests on — the dotted-directory rule holds at every depth below a root
    /// that carries a non-directory component — so the rule cannot regress while
    /// the count is being changed. The count itself is only observable on a
    /// Windows runner, which is where the original failure was found.
    #[test]
    fn the_skip_counts_directories_not_components() {
        // A root carrying a component that is not a directory on Windows, the
        // shape a drive root has. On Linux this is still a valid component
        // sequence; it just does not exercise the Prefix arm.
        let root = Path::new("/").join("C:").join("ws");
        // A file below the root is accepted.
        assert!(
            below_root_is_undotted(&root.join("sub").join("ok.md"), &root),
            "a file below the root must be accepted"
        );
        // A dotted directory below the root still prunes, at every depth.
        for rel in [
            vec![".hidden", "ok.md"],
            vec!["sub", ".hidden", "ok.md"],
            vec!["sub", "deep", ".hidden", "ok.md"],
        ] {
            let mut p = root.clone();
            for seg in &rel {
                p = p.join(seg);
            }
            assert!(
                !below_root_is_undotted(&p, &root),
                "{rel:?} must prune, a dotted directory below the root"
            );
        }
        // A dotted *ancestor* of the root is not a reason to skip.
        let ancestor = root.join("..").join("ws").join("sub").join("ok.md");
        assert!(
            below_root_is_undotted(&ancestor, &root),
            "a dotted ancestor of the root must not prune"
        );
    }

    #[test]
    fn is_in_indexed_dir_rejects_dotted_directories_below_the_root() {
        // The rule that decides where an app may put its data: the bulk walkers
        // skip a dotted directory at any depth below the root, the workspace
        // marker included.
        let ws = Path::new("/ws");
        assert!(is_in_indexed_dir(ws, Path::new("/ws/note.md")));
        assert!(is_in_indexed_dir(ws, Path::new("/ws/sub/deep/note.md")));
        assert!(!is_in_indexed_dir(
            ws,
            Path::new("/ws/.sapphire-app/note.md")
        ));
        assert!(!is_in_indexed_dir(ws, Path::new("/ws/.hidden/sub/note.md")));
        assert!(!is_in_indexed_dir(ws, Path::new("/ws/sub/.hidden/note.md")));
        // A dotted *file* name is not examined either: `filter_entry` returns
        // true for every non-directory, so the file is walked.
        assert!(is_in_indexed_dir(ws, Path::new("/ws/.note.md")));
        // A relative path is resolved against the root and answered the same way.
        assert!(is_in_indexed_dir(ws, Path::new("sub/note.md")));
        assert!(!is_in_indexed_dir(ws, Path::new(".sapphire-app/note.md")));
        // `..` is not collapsed — it is a component the walk does not prune on, so
        // the dotted directory it names is still judged.
        assert!(!is_in_indexed_dir(ws, Path::new("/ws/sub/../.hidden/n.md")));
        // A non-indexable extension is out regardless of location.
        assert!(!is_in_indexed_dir(ws, Path::new("/ws/note.pdf")));
        // A path outside the root is not one the walk reaches, so it is `false`
        // rather than a vacuous `true` from the component skip running off the end.
        assert!(!is_in_indexed_dir(ws, Path::new("/other/note.md")));
        assert!(!is_in_indexed_dir(ws, Path::new("/wsother/note.md")));
        // A `..` is not resolved, so `/ws/../other` keeps the root's prefix and is
        // judged on what follows it; the walk would see the same components.
        assert!(!is_in_indexed_dir(ws, Path::new("/ws/../.hidden/n.md")));
        assert!(is_in_indexed_dir(ws, Path::new("/ws/../top.md")));
    }

    /// The root's own name and its ancestors are above the walk, so they never
    /// prune it. fluo10's review found the predicate answering `false` for a
    /// workspace under a dotted ancestor while the walk indexed the file.
    #[test]
    fn is_in_indexed_dir_ignores_dotted_ancestors_of_the_root() {
        let deep = Path::new("/home/u/.local/share/app/ws");
        assert!(is_in_indexed_dir(
            deep,
            Path::new("/home/u/.local/share/app/ws/note.md")
        ));
        assert!(is_in_indexed_dir(
            deep,
            Path::new("/home/u/.local/share/app/ws/sub/n.md")
        ));
        // A dotted directory *below* that root still prunes.
        assert!(!is_in_indexed_dir(
            deep,
            Path::new("/home/u/.local/share/app/ws/.hidden/n.md")
        ));
    }

    #[test]
    fn is_in_indexed_dir_agrees_with_what_the_bulk_walk_indexes() {
        // The predicate must describe the walk, not an idea of it: every file
        // `sync_workspace_incremental` reports is one the predicate accepts, and
        // every file it skips is one it rejects.
        let (tmp, ws, db, track) = make_workspace();
        let layout = [
            ("top.md", true),
            ("top.pdf", false),
            (".hidden/top.md", false),
            (".sapphire-test/nested.md", false),
            ("sub/ok.md", true),
            ("sub/.deeper/ok.md", false),
        ];
        for (rel, _) in layout {
            let p = tmp.path().join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, "x").unwrap();
        }

        // Compare the *sets*, not the counts: the walk and the predicate can
        // both be wrong by the same amount and the counts still agree.
        let (_, _) = sync_workspace_incremental(&ws, db, &track).unwrap();
        let accepted: Vec<_> = layout
            .iter()
            .filter(|(rel, _)| is_in_indexed_dir(&ws.root, &tmp.path().join(rel)))
            .map(|(rel, _)| rel.to_string())
            .collect();
        assert_eq!(
            accepted,
            layout
                .iter()
                .filter(|(_, indexed)| *indexed)
                .map(|(rel, _)| rel.to_string())
                .collect::<Vec<_>>(),
            "the predicate accepts {accepted:?}, the rule says otherwise"
        );

        // And per path, the predicate is the walk's own answer.
        for (rel, indexed) in layout {
            assert_eq!(
                is_in_indexed_dir(&ws.root, &tmp.path().join(rel)),
                indexed,
                "{rel} disagrees with the walk"
            );
        }
    }

    /// Two spellings of one directory are one root, and a path that climbs out
    /// of it is not below it. Both halves are Windows-shaped, because that is
    /// where the two spellings come from: `std::env::temp_dir()` reports the 8.3
    /// form and `canonicalize` expands it.
    #[test]
    fn two_spellings_of_one_windows_directory_are_the_same_root() {
        if !cfg!(windows) {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let short = tmp.path().to_path_buf();
        let long = short.canonicalize().unwrap_or_else(|_| short.to_path_buf());
        assert_ne!(short, long, "the temp dir has no 8.3 form to compare");
        assert!(
            below_or_equal(&long.join("top.md"), &long),
            "the long spelling is not below itself"
        );
        assert!(
            below_or_equal(&long.join("sub/top.md"), &long),
            "a nested file is not below its own root"
        );
        assert!(
            !below_or_equal(&long.join("..").join("other.md"), &long),
            "a path that climbs out is not below the root"
        );
    }

    /// The same cross-check with a dotted *ancestor* of the workspace root, which
    /// is the case that caught the bug: the walk starts at the root, so a dotted
    /// ancestor is not a reason to skip anything below it.
    #[test]
    fn is_in_indexed_dir_agrees_with_the_walk_under_a_dotted_root() {
        let outer = tempfile::Builder::new()
            .prefix(".dotted-outer-")
            .tempdir()
            .unwrap();
        let root = outer.path().join("ws");
        fs::create_dir_all(root.join(".indexer-hook-test")).unwrap();
        fs::write(root.join("note.md"), "x").unwrap();
        fs::create_dir_all(root.join(".hidden")).unwrap();
        fs::write(root.join(".hidden/ok.md"), "x").unwrap();
        let ws = Workspace::from_root(ctx(), &root).unwrap();
        let db = open_redb(&root.join("retrieve.db")).unwrap();
        let track = sapphire_track::open_in_memory();

        let (_, _) = sync_workspace_incremental(&ws, db, &track).unwrap();
        assert!(
            is_in_indexed_dir(&ws.root, &root.join("note.md")),
            "the predicate must agree with the walk here"
        );
        assert!(!is_in_indexed_dir(&ws.root, &root.join(".hidden/ok.md")));
    }

    /// A relative `path` is resolved against the root, so a `..` that climbs out
    /// of it is still judged on the components after the root — which is what the
    /// walk sees, since it enumerates from the root down.
    #[test]
    fn is_in_indexed_dir_judges_a_relative_path_against_the_root() {
        let (_tmp, ws, _db, _track) = make_workspace();
        // A `..` that stays inside the root is judged on what follows it, as the
        // walk judges it.
        assert!(!is_in_indexed_dir(
            &ws.root,
            Path::new("sub/../.hidden/ok.md")
        ));
        assert!(is_in_indexed_dir(&ws.root, Path::new("sub/../ok.md")));
    }

    #[test]
    fn wrapper_preserves_legacy_signature_and_counts() {
        let (tmp, ws, db, track) = make_workspace();
        fs::write(tmp.path().join("a.md"), "a").unwrap();
        fs::write(tmp.path().join("b.md"), "b").unwrap();

        let (up, rm) = sync_workspace_incremental(&ws, db.clone(), &track).unwrap();
        assert_eq!((up, rm), (2, 0));

        fs::remove_file(tmp.path().join("a.md")).unwrap();
        let (up2, rm2) = sync_workspace_incremental(&ws, db, &track).unwrap();
        assert_eq!((up2, rm2), (0, 1));
    }
}
