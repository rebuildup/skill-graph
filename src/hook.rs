//! Runtime hook entry point — Rust port of the v0.3.x
//! `skill-graph-recommend-hook` shell script.
//!
//! `skill-graph hook <runtime> <prompt|skill-load>` reads one hook payload
//! JSON on stdin, emits Skill Usage Events (contracts/v1) to the JSONL event
//! log, and prints the runtime hook response (additionalContext injection)
//! on stdout. Fails open: any internal error still exits 0.
//!
//! Env (same contract as the shell hook):
//!   SKILL_GRAPH_ROOTS        colon-separated skill roots
//!   SKILL_GRAPH_EVENT_LOG    JSONL event log
//!                            (default <state-root>/events.jsonl)
//!   SKILL_GRAPH_HOOK_STATE   dedup marker dir
//!                            (default <state-root>/hook-state)
//!   <state-root>             ${XDG_STATE_HOME}/skill-graph, else
//!                            ${HOME}/.local/state/skill-graph, else
//!                            ${TMPDIR}/skill-graph — per-user by
//!                            default so shared /tmp cannot collide
//!                            state across accounts (#225 D06)
//!   SKILL_GRAPH_EVENT_LOG_MAX rotate log above this many bytes (64 MiB)
//!   SKILL_GRAPH_HOOK_NOSTATE=1  no-save mode: no markers, no event
//!                            writes, no `.recommended` session state

use crate::engine::discovery::discover;
use crate::engine::resolver::build;
use crate::engine::search::recommend_with_degradation;
use crate::events::{
    self, Detection, ObservedVia, RecommendedSkill, Runtime, SkillUsageEvent, Trigger,
};
use serde_json::{Value, json};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

const LOAD_GRADE: [Detection; 5] = [
    Detection::FileRead,
    Detection::PathReference,
    Detection::NativeInvocation,
    Detection::Inferred,
    Detection::Applied,
];

/// Bound on skill names retained in a session's `.recommended` state
/// file — matches `events::MAX_RECOMMENDED`, the largest `recommended[]`
/// set a single event can carry (v1.0.0 spec §3, issue #353).
const MAX_SESSION_RECOMMENDED: usize = events::MAX_RECOMMENDED;

/// Agent-facing hook output drains normal continuation pages automatically,
/// but stays bounded for both context size and repeated whole-source scans.
/// If either bound is reached, the final page keeps its exact cursor visible.
const REFERENCE_DELIVERY_PAGE_ITEMS: usize = 32;
const MAX_REFERENCE_DELIVERY_PAGES: usize = 8;
const MAX_REFERENCE_CONTEXT_BYTES: usize = 192 * 1024;
// Agent-facing reference rendering leaves room for surrounding labels,
// instructions, multi-skill load output, and separators. Prompt paths are
// capped at 4 KiB; load recommendation paths are capped at 512 bytes. The
// remaining margin covers the bounded per-payload load contexts so the
// complete injected context stays within MAX_REFERENCE_CONTEXT_BYTES.
const MAX_REFERENCE_CONTEXT_PREFIX_BYTES: usize = 64 * 1024;
const MAX_REFERENCE_RENDER_BYTES: usize =
    MAX_REFERENCE_CONTEXT_BYTES - MAX_REFERENCE_CONTEXT_PREFIX_BYTES;
const MAX_INJECTED_PATH_BYTES: usize = 4 * 1024;
const MAX_LOAD_LABEL_PATH_BYTES: usize = 512;

struct HookEnv {
    runtime: Runtime,
    nostate: bool,
    /// True when the state dir resolved to a symlink (shared-TMPDIR
    /// planting); all state reads/writes are skipped but the event log
    /// still records observations.
    state_disabled: bool,
    event_log: PathBuf,
    state_dir: PathBuf,
    event_log_max: u64,
    /// Filesystem-safe session key for state files — always non-empty.
    /// Includes the runtime so identical session ids emitted by different
    /// runtimes (e.g. claude-code and codex) cannot share dedup or
    /// recommended-skill state (#225).
    session_id: String,
    /// Unix-only dirfd anchoring the state dir: opened once with
    /// O_NOFOLLOW|O_DIRECTORY and verified dir+euid-owned, so every
    /// state file op resolves names relative to this fd via openat/
    /// fstatat and a post-check swap of the state-dir entry in shared
    /// TMPDIR cannot redirect reads or writes (#225).
    #[cfg(unix)]
    state_fd: Option<std::fs::File>,
    /// Contract session id for emitted events: normalized once from the
    /// raw payload id via `events::SessionId::normalize`. The type makes
    /// re-normalization impossible — constructors take `&SessionId`, so
    /// a transform output (reserved `-`+32hex shape) can never be fed
    /// through the transform a second time and split the session's
    /// funnel state (#225 r6).
    event_session_id: events::SessionId,
    timestamp: String,
}

/// Absolute-path env var, or None when unset/relative/empty.
fn env_absolute_path(var: &str) -> Option<PathBuf> {
    std::env::var(var).ok().and_then(|v| {
        let p = PathBuf::from(v);
        p.is_absolute().then_some(p)
    })
}

/// Per-user state root (#225 D06): shared TMPDIR defaults let two
/// accounts on one host collide on `skill-graph-events.jsonl` and the
/// hook-state dir. Prefer XDG/HOME so state is account-scoped; TMPDIR
/// remains only as a last resort when no home is knowable. Parity with
/// the OpenCode plugin's EVENT_LOG default.
fn per_user_state_root() -> PathBuf {
    if let Some(xdg) = env_absolute_path("XDG_STATE_HOME") {
        return xdg.join("skill-graph");
    }
    if let Some(home) = env_absolute_path("HOME") {
        return home.join(".local").join("state").join("skill-graph");
    }
    env_absolute_path("TMPDIR")
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("skill-graph")
}

impl HookEnv {
    fn from_payload(runtime: Runtime, payload: &Value) -> Self {
        // Env-supplied paths must be absolute — same policy as the
        // adapter's HOME/XDG handling: a relative value would resolve
        // against the hook's cwd (the project tree) and drop state/log
        // files there (#144 r13).
        let state_root = per_user_state_root();
        let session_id = payload
            .get("session_id")
            .or_else(|| payload.get("sessionID"))
            .or_else(|| payload.get("sessionId"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let event_session_id = events::SessionId::normalize(session_id);
        Self {
            runtime,
            nostate: std::env::var("SKILL_GRAPH_HOOK_NOSTATE").as_deref() == Ok("1"),
            // A session id that sanitizes to empty is unattributable:
            // every such session must NOT share one "unknown" dedup or
            // recommended-skill namespace — skip state reads/writes
            // entirely while the event log still records observations
            // (#225).
            state_disabled: event_session_id.is_empty(),
            event_log: env_absolute_path("SKILL_GRAPH_EVENT_LOG")
                .unwrap_or_else(|| state_root.join("events.jsonl")),
            state_dir: env_absolute_path("SKILL_GRAPH_HOOK_STATE")
                .unwrap_or_else(|| state_root.join("hook-state")),
            event_log_max: std::env::var("SKILL_GRAPH_EVENT_LOG_MAX")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(64 * 1024 * 1024),
            // State files key off the contract session id scoped by
            // runtime: distinct all-invalid payload ids (hashed apart by
            // sanitize_session_id) and cross-runtime id collisions do
            // not share one dedup namespace. An absent id disables state
            // entirely via state_disabled above (#225).
            session_id: format!("{}-{}", runtime.as_str(), event_session_id),
            #[cfg(unix)]
            state_fd: None,
            event_session_id,
            timestamp: events::rfc3339_now(),
        }
    }

    fn log_event(&self, event: &SkillUsageEvent) {
        if self.nostate {
            return;
        }
        let Ok(line) = serde_json::to_string(event) else {
            return;
        };
        if let Some(parent) = self.event_log.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        // Rotation must not follow symlinks: symlink_metadata reports the
        // link itself, so a planted symlink (or FIFO) at the log path is
        // never renamed — parity with the OpenCode plugin's lstatSync.
        // #225 D03: the same trust contract as the append path applies
        // BEFORE the rename — a foreign-owned or multiply-linked log is
        // never rotated aside (the subsequent open+fd_writeable would
        // refuse the append anyway, but the rename itself must not
        // disturb a file we do not own). On unix the rename itself is
        // dirfd-anchored (rotate_event_log, #355) so this path-based
        // check is only the pre-filter.
        let rotatable = std::fs::symlink_metadata(&self.event_log)
            .map(|meta| {
                meta.is_file() && meta.len() > self.event_log_max && log_meta_trusted(&meta)
            })
            .unwrap_or(false);
        if rotatable {
            self.rotate_event_log();
        }
        use std::io::Write;
        let mut opts = std::fs::OpenOptions::new();
        opts.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        no_follow(&mut opts);
        let Ok(f) = opts.open(&self.event_log) else {
            return;
        };
        // Shared-TMPDIR contract (docs/specs/contracts.md): the opened fd —
        // never the path — decides writability. A foreign-owned, non-regular,
        // or multiply-linked file is skipped fail-open, and permissions are
        // tightened via fchmod on the fd so a path swap cannot redirect the
        // chmod (issue #169, audit D-01).
        if !fd_writeable(&f) {
            return;
        }
        let mut f = f;
        restrict_perms_fd(&f);
        // Single write_all of the complete line: writeln!/write_fmt issues
        // one write(2) per format piece, so two hook processes could
        // interleave and concatenate JSON objects on one line (#471).
        // O_APPEND makes each write() land atomically at EOF.
        let mut buf = line.into_bytes();
        buf.push(b'\n');
        let _ = f.write_all(&buf);
    }

    /// Rotate the event log to `<log>.1` (v0.3.x convention).
    ///
    /// On unix the trust check and the rename are anchored to a dirfd
    /// opened on the log's PARENT directory: `open_state_dir` pins an
    /// euid-owned directory inode, `fd_stat` re-verifies the log entry
    /// via fstatat(AT_SYMLINK_NOFOLLOW), and `renameat` resolves both
    /// names relative to that fd — so swapping the parent directory
    /// entry after the path-based pre-check cannot redirect either
    /// operation (#355). The residual window is the log's own directory
    /// entry swapped between fstatat and renameat; it is bounded
    /// because rename(2) never follows symlinks — a planted link or
    /// foreign file is only moved aside, never written through, and
    /// the append path re-verifies the opened fd before writing.
    ///
    /// When the parent cannot be anchored (not an euid-owned directory,
    /// e.g. SKILL_GRAPH_EVENT_LOG pointing into a shared or admin-owned
    /// dir) the previous path-based rename is kept — the TOCTOU then
    /// persists only where no trusted anchor exists. Non-unix keeps
    /// path semantics.
    fn rotate_event_log(&self) {
        #[cfg(unix)]
        {
            let (Some(parent), Some(name)) = (self.event_log.parent(), self.event_log.file_name())
            else {
                return;
            };
            if let Ok(dirfd) = open_state_dir(parent) {
                // Re-verify through the anchored dirfd — never trust
                // the earlier path-based symlink_metadata alone.
                let trusted = fd_stat_os(&dirfd, name)
                    .is_some_and(|st| log_stat_trusted(&st, self.event_log_max));
                if trusted {
                    let mut rotated = name.to_os_string();
                    rotated.push(".1");
                    // No path-based retry on failure: `event_log` may
                    // now resolve through a swapped parent entry.
                    let _ = renameat_state(&dirfd, name, &rotated);
                }
                return;
            }
            // Parent could not be anchored — fall through to the
            // path-based rename (documented residual risk).
        }
        // v0.3.x convention: append ".1" to the full log path.
        let rotated = PathBuf::from(format!("{}.1", self.event_log.display()));
        let _ = std::fs::rename(&self.event_log, rotated);
    }

    fn marker_exists(&self, dedup_key: &str) -> bool {
        // A planted symlink must not satisfy dedup, and a foreign-owned
        // marker must not suppress recommendations either — shared
        // TMPDIR writers verify ownership before trusting state.
        if self.nostate || self.state_disabled {
            return false;
        }
        #[cfg(unix)]
        {
            let Some(fd) = self.state_fd.as_ref() else {
                return false;
            };
            // fstatat relative to the anchored dirfd: the directory
            // entry cannot be swapped out from under the lookup (#225).
            fd_stat(fd, &self.marker_name(dedup_key)).is_some_and(|st| stat_trusted_state(&st))
        }
        #[cfg(not(unix))]
        {
            self.marker_path(dedup_key)
                .symlink_metadata()
                .map(|m| m.is_file() && meta_owned_by_euid(&m))
                .unwrap_or(false)
        }
    }

    /// Atomically claim the dedup marker (#225 C04/C06): returns
    /// `Some(true)` when THIS call created the marker, `Some(false)`
    /// when a TRUSTED marker already exists (dedup hit), and `None`
    /// when the state backend failed OR an existing entry fails the
    /// trust contract — callers treat `None` as "proceed without dedup"
    /// (fail-open) rather than suppressing a recommendation on a
    /// transient state error or letting an untrusted squatter suppress
    /// it forever (#354). The create is O_EXCL: two concurrent hooks
    /// evaluating the same prompt cannot both win the claim, closing
    /// the check-then-create race where both would inject.
    fn try_claim_marker(&self, dedup_key: &str) -> Option<bool> {
        if self.nostate || self.state_disabled {
            return None;
        }
        let name = self.marker_name(dedup_key);
        #[cfg(unix)]
        {
            let fd = self.state_fd.as_ref()?;
            use std::os::unix::io::{AsRawFd, FromRawFd};
            let c = std::ffi::CString::new(name.as_str()).ok()?;
            // SAFETY: `fd` is open; `c` is a valid relative name; the
            // mode argument is only consulted with O_CREAT.
            let raw = unsafe {
                libc::openat(
                    fd.as_raw_fd(),
                    c.as_ptr(),
                    libc::O_WRONLY
                        | libc::O_CREAT
                        | libc::O_EXCL
                        | libc::O_NOFOLLOW
                        | libc::O_NONBLOCK
                        | libc::O_CLOEXEC,
                    0o600,
                )
            };
            if raw >= 0 {
                // SAFETY: `raw` is a fresh open file descriptor.
                let f = unsafe { std::fs::File::from_raw_fd(raw) };
                if !fd_writeable(&f) {
                    // O_EXCL just created this entry, so it cannot be a
                    // squatter — but leaving an unwritable marker
                    // behind would make the NEXT call read it as a
                    // trusted dedup hit and suppress the recommendation
                    // (#354). Remove only the entry we created.
                    unsafe { libc::unlinkat(fd.as_raw_fd(), c.as_ptr(), 0) };
                    return None;
                }
                restrict_perms_fd(&f);
                return Some(true);
            }
            if std::io::Error::last_os_error().raw_os_error() == Some(libc::EEXIST) {
                // A marker exists: it is a dedup hit ONLY when it
                // satisfies the same trust contract as marker_exists
                // (regular, euid-owned, single link — fstatat never
                // follows the final symlink). An untrusted entry
                // (planted symlink, foreign-owned, hardlinked) or one
                // that vanished between EEXIST and fstatat yields
                // `None`: proceed without dedup instead of letting a
                // squatter suppress recommendations permanently
                // (#354).
                return match fd_stat(fd, &name) {
                    Some(st) if stat_trusted_state(&st) => Some(false),
                    _ => None,
                };
            }
            None
        }
        #[cfg(not(unix))]
        {
            let path = self.marker_path(dedup_key);
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let mut opts = std::fs::OpenOptions::new();
            opts.write(true).create_new(true);
            no_follow(&mut opts);
            match opts.open(&path) {
                Ok(f) => {
                    if !fd_writeable(&f) {
                        // Same asymmetry as the unix path: the entry we
                        // just created must not become a trusted dedup
                        // hit on the next call (#354).
                        let _ = std::fs::remove_file(&path);
                        return None;
                    }
                    restrict_perms_fd(&f);
                    Some(true)
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    // Dedup hit only for a trusted marker — same
                    // contract as marker_exists. Untrusted squatters
                    // yield None (proceed without dedup), never
                    // Some(false) (#354).
                    let trusted = path
                        .symlink_metadata()
                        .map(|m| {
                            m.is_file() && !m.file_type().is_symlink() && meta_owned_by_euid(&m)
                        })
                        .unwrap_or(false);
                    if trusted { Some(false) } else { None }
                }
                Err(_) => None,
            }
        }
    }

    /// State file names are relative to the anchored state dir on unix
    /// (resolved via the dirfd, never re-resolved by path) and joined
    /// under `state_dir` elsewhere (#225).
    fn marker_name(&self, dedup_key: &str) -> String {
        // Marker names: <runtime>-<session>.<sha256-16(dedup_key)> —
        // the runtime prefix keeps identical session ids in different
        // runtimes from sharing dedup state, and the digest keeps
        // distinct dedup keys collision-free (#225 C05: the old POSIX
        // cksum is CRC32 — two different prompts could share a marker
        // and suppress each other's recommendations).
        let key_hash = &events::sha256_hex(dedup_key.as_bytes())[..16];
        format!("{}.{key_hash}", self.session_id)
    }

    #[cfg(not(unix))]
    fn marker_path(&self, dedup_key: &str) -> PathBuf {
        self.state_dir.join(self.marker_name(dedup_key))
    }

    /// Per-session record of skill names surfaced by prompt-mode
    /// recommendations (issue #128, v1.0.0 spec §3). Names only —
    /// prompt text, commands, and tool responses are never persisted
    /// here. The file name carries the same `<runtime>-<session>`
    /// state key as markers, so runtimes and unattributable sessions
    /// never share it (#225).
    fn recommended_name(&self) -> String {
        format!("{}.recommended", self.session_id)
    }

    #[cfg(not(unix))]
    fn recommended_path(&self) -> PathBuf {
        self.state_dir.join(self.recommended_name())
    }

    /// Skill names this session's prompt mode already surfaced, read
    /// back as skill-load recommendation context (v1.0.0 spec §3).
    /// Reads go through the same trust contract as markers: the
    /// dirfd-anchored fstatat lookup never follows a planted symlink,
    /// the file must be regular + euid-owned + single-link, and a
    /// hard byte cap keeps a hostile oversized file from making the
    /// hook read unboundedly. Anything untrusted reads as empty
    /// (fail-open); only valid skill names are retained.
    fn session_recommended(&self) -> Vec<String> {
        if self.nostate || self.state_disabled {
            return Vec::new();
        }
        /// Same bound the write side can produce (32 names × ≤64
        /// chars + newlines ≈ 2 KiB); 64 KiB leaves generous headroom
        /// for hand-edited files while capping hostile ones.
        const MAX_STATE_BYTES: u64 = 64 * 1024;
        let mut buf = String::new();
        #[cfg(unix)]
        {
            let Some(fd) = self.state_fd.as_ref() else {
                return Vec::new();
            };
            // Size/type/owner gate BEFORE open via fstatat on the
            // anchored dirfd — a planted FIFO, symlink, hardlink, or
            // oversized file never reaches open(2), and the directory
            // entry cannot be swapped out from under the lookup (#225).
            let Some(st) = fd_stat(fd, &self.recommended_name()) else {
                return Vec::new();
            };
            if !stat_trusted_state(&st) || st.st_size > MAX_STATE_BYTES as i64 {
                return Vec::new();
            }
            let Some(f) = openat_state(fd, &self.recommended_name(), false) else {
                return Vec::new();
            };
            // Post-open re-check: the dirfd anchors the DIRECTORY, but
            // the entry itself could have been replaced between
            // fstatat and openat — only a trusted fd's contents count.
            if !fd_writeable(&f) {
                return Vec::new();
            }
            use std::io::Read;
            if f.take(MAX_STATE_BYTES + 1)
                .read_to_string(&mut buf)
                .is_err()
            {
                return Vec::new();
            }
        }
        #[cfg(not(unix))]
        {
            let path = self.recommended_path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                return Vec::new();
            };
            if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_STATE_BYTES {
                return Vec::new();
            }
            let mut opts = std::fs::OpenOptions::new();
            opts.read(true);
            no_follow(&mut opts);
            let Ok(f) = opts.open(&path) else {
                return Vec::new();
            };
            use std::io::Read;
            if f.take(MAX_STATE_BYTES + 1)
                .read_to_string(&mut buf)
                .is_err()
            {
                return Vec::new();
            }
        }
        let mut seen = std::collections::HashSet::new();
        buf.lines()
            .filter(|l| {
                !l.is_empty()
                    && crate::engine::parser::valid_skill_name(l)
                    && seen.insert((*l).to_string())
            })
            .take(MAX_SESSION_RECOMMENDED)
            .map(str::to_string)
            .collect()
    }

    /// Merge newly surfaced names into the session's `.recommended`
    /// record (deduped, capped at MAX_SESSION_RECOMMENDED, oldest
    /// evicted first). Same shared-TMPDIR contract as the event log:
    /// refuse foreign-owned, non-regular, or multiply-linked targets;
    /// the truncate happens via `set_len` only AFTER the opened fd
    /// passed the check, so a hostile pre-existing file is never
    /// damaged before we decline to write it (#225 D01/D05).
    fn record_recommended(&self, names: &[String]) {
        if self.nostate || self.state_disabled || names.is_empty() {
            return;
        }
        let mut all = self.session_recommended();
        for n in names {
            if crate::engine::parser::valid_skill_name(n) && !all.contains(n) {
                all.push(n.clone());
            }
        }
        if all.len() > MAX_SESSION_RECOMMENDED {
            all.drain(..all.len() - MAX_SESSION_RECOMMENDED);
        }
        if all.is_empty() {
            return;
        }
        #[cfg(unix)]
        let f = {
            let Some(dirfd) = self.state_fd.as_ref() else {
                return;
            };
            let Some(f) = openat_state(dirfd, &self.recommended_name(), true) else {
                return;
            };
            f
        };
        #[cfg(not(unix))]
        let f = {
            let path = self.recommended_path();
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let mut opts = std::fs::OpenOptions::new();
            // No O_TRUNC here: truncation at open time would destroy a
            // foreign-owned or multiply-linked file before fd_writeable
            // can refuse it. set_len(0) below truncates only after the
            // opened fd passed the shared-TMPDIR contract.
            opts.create(true).write(true);
            no_follow(&mut opts);
            let Ok(f) = opts.open(path) else {
                return;
            };
            f
        };
        if !fd_writeable(&f) {
            return;
        }
        let mut f = f;
        restrict_perms_fd(&f);
        use std::io::Write;
        if f.set_len(0).is_err() {
            return;
        }
        let _ = f.write_all((all.join("\n") + "\n").as_bytes());
    }
}

/// Open the state dir anchored: O_NOFOLLOW|O_DIRECTORY refuse a symlinked
/// or non-directory final component at open time, and the fd is verified
/// to be an euid-owned directory before use. All state file ops then go
/// through openat/fstatat relative to this fd — after the open, swapping
/// the directory entry in shared TMPDIR cannot redirect them (#225).
#[cfg(unix)]
fn open_state_dir(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::io::FromRawFd;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "state dir path contains NUL",
        )
    })?;
    // SAFETY: `c` is a valid NUL-terminated path; flags refuse a
    // symlinked or non-directory final component. The returned fd is
    // verified before use.
    let raw = unsafe {
        libc::open(
            c.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if raw < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `raw` is a fresh open file descriptor.
    let f = unsafe { std::fs::File::from_raw_fd(raw) };
    let md = f.metadata()?;
    // An attacker-precreated state dir in shared TMPDIR is
    // attacker-owned and its entry can be swapped at will — only an
    // euid-owned directory is a trustworthy anchor.
    if !md.is_dir() || md.uid() != unsafe { libc::geteuid() } {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "state dir is not an euid-owned directory",
        ));
    }
    Ok(f)
}

/// fstatat relative to the anchored state dir — never re-resolves the
/// directory path, so the lookup cannot be redirected by swapping the
/// state-dir entry (#225). AT_SYMLINK_NOFOLLOW reports a planted link
/// itself rather than its target.
#[cfg(unix)]
fn fd_stat(dirfd: &std::fs::File, name: &str) -> Option<libc::stat> {
    fd_stat_os(dirfd, std::ffi::OsStr::new(name))
}

/// OsStr variant of [`fd_stat`] for names that are not known to be
/// UTF-8 (the event log's file name, #355).
#[cfg(unix)]
fn fd_stat_os(dirfd: &std::fs::File, name: &std::ffi::OsStr) -> Option<libc::stat> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::io::AsRawFd;
    let c = std::ffi::CString::new(name.as_bytes()).ok()?;
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: `dirfd` is open; `st` is a valid out-pointer; `c` is a
    // valid NUL-terminated relative name (state file names contain no
    // `/` or NUL by construction).
    let rc = unsafe {
        libc::fstatat(
            dirfd.as_raw_fd(),
            c.as_ptr(),
            &mut st,
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    (rc == 0).then_some(st)
}

/// Rotation-source trust evaluated via fstatat on the anchored log
/// dir — the dirfd counterpart of the path-based `is_file()` +
/// `log_meta_trusted` + size pre-check in `log_event` (#355): regular
/// file, euid-owned, single link, over the configured cap.
#[cfg(unix)]
fn log_stat_trusted(st: &libc::stat, max: u64) -> bool {
    st.st_mode & libc::S_IFMT == libc::S_IFREG
        && st.st_uid == unsafe { libc::geteuid() }
        && st.st_nlink == 1
        && st.st_size >= 0
        && st.st_size as u64 > max
}

/// renameat(2) with both names resolved relative to the anchored log
/// dir: neither the source nor the ".1" destination re-resolves the
/// parent path, so a swapped directory entry cannot redirect the
/// rename (#355). `from`/`to` must be single path components (no `/`);
/// file_name()-derived names satisfy that. Best-effort: false on any
/// failure, callers fail open.
#[cfg(unix)]
fn renameat_state(dirfd: &std::fs::File, from: &std::ffi::OsStr, to: &std::ffi::OsStr) -> bool {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::io::AsRawFd;
    let (Ok(a), Ok(b)) = (
        std::ffi::CString::new(from.as_bytes()),
        std::ffi::CString::new(to.as_bytes()),
    ) else {
        return false;
    };
    // SAFETY: `dirfd` is open; `a`/`b` are valid NUL-terminated
    // relative names.
    unsafe { libc::renameat(dirfd.as_raw_fd(), a.as_ptr(), dirfd.as_raw_fd(), b.as_ptr()) == 0 }
}

/// openat relative to the anchored state dir with O_NOFOLLOW (and
/// O_NONBLOCK so a planted FIFO cannot hang the open) — `create`
/// selects O_WRONLY|O_CREAT with mode 0600 for the write paths. Used
/// by the `.recommended` session-state file; dedup markers keep their
/// own O_EXCL claim path in `try_claim_marker`.
#[cfg(unix)]
fn openat_state(dirfd: &std::fs::File, name: &str, create: bool) -> Option<std::fs::File> {
    use std::os::unix::io::{AsRawFd, FromRawFd};
    let c = std::ffi::CString::new(name).ok()?;
    let flags = if create {
        libc::O_WRONLY | libc::O_CREAT
    } else {
        libc::O_RDONLY
    };
    // SAFETY: `dirfd` is open; `c` is a valid relative name; the mode
    // argument is only consulted with O_CREAT.
    let raw = unsafe {
        libc::openat(
            dirfd.as_raw_fd(),
            c.as_ptr(),
            flags | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
            0o600,
        )
    };
    if raw < 0 {
        return None;
    }
    // SAFETY: `raw` is a fresh open file descriptor.
    Some(unsafe { std::fs::File::from_raw_fd(raw) })
}

/// Trusted state-file metadata from fstatat (which never follows the
/// final symlink): regular file, owned by our euid, single link. The
/// nlink check applies to READS too (#225 D05): a multiply-linked
/// marker is reachable through a path whose lifecycle we do not
/// control, so it must not satisfy dedup — same contract as the write
/// side's fd_writeable.
#[cfg(unix)]
fn stat_trusted_state(st: &libc::stat) -> bool {
    st.st_mode & libc::S_IFMT == libc::S_IFREG
        && st.st_uid == unsafe { libc::geteuid() }
        && st.st_nlink == 1
}

/// fd-based permission tightening for files we write (event log, markers,
/// session state). fchmod on the already-open File means a path swap
/// between open and chmod cannot redirect the mode change — the old
/// path-based chmod had exactly that TOCTOU (issue #169, audit D-01).
/// Best-effort: state lives under a shared TMPDIR, so files must not be
/// world-readable even though contents are already minimized.
#[cfg(unix)]
fn restrict_perms_fd(f: &std::fs::File) {
    use std::os::unix::fs::PermissionsExt;
    let _ = f.set_permissions(std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_perms_fd(_f: &std::fs::File) {}

/// 0700 on the state dir, applied through the already-verified dirfd:
/// fchmod on the fd can never be redirected by swapping the directory
/// entry after open — the path-based variant it replaces could be
/// aimed at an arbitrary euid-owned directory via a planted symlink
/// (#225 re-review).
#[cfg(unix)]
fn restrict_dir_fd(f: &std::fs::File) -> bool {
    use std::os::unix::fs::PermissionsExt;
    f.set_permissions(std::fs::Permissions::from_mode(0o700))
        .is_ok()
}

#[cfg(not(unix))]
fn restrict_dir_perms(_path: &std::path::Path) {}

/// Post-open check for every file we write: regular file, owned by our
/// euid, single link. `nlink > 1` means the inode is reachable through
/// another path whose lifecycle we do not control — appending would
/// modify every link, so fail open instead. This is the Rust-side
/// counterpart of the OpenCode plugin's `st.uid !== getuid()` refusal,
/// extended to non-regular files and hardlinks (issue #169).
#[cfg(unix)]
fn fd_writeable(f: &std::fs::File) -> bool {
    use std::os::unix::fs::MetadataExt;
    f.metadata()
        .map(|m| m.is_file() && m.uid() == unsafe { libc::geteuid() } && m.nlink() == 1)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn fd_writeable(_f: &std::fs::File) -> bool {
    true
}

/// Ownership/link-count trust for the event log evaluated on
/// symlink_metadata (never follows the final link) — the pre-rename
/// counterpart of fd_writeable's post-open check (#225 D03).
#[cfg(unix)]
fn log_meta_trusted(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    meta.uid() == unsafe { libc::geteuid() } && meta.nlink() == 1
}

#[cfg(not(unix))]
fn log_meta_trusted(_meta: &std::fs::Metadata) -> bool {
    true
}

/// Path of an open fd's directory — used to list the anchored state
/// dir WITHOUT re-resolving `state_dir` (a swapped TMPDIR entry cannot
/// redirect the listing to a different directory). Linux uses
/// /proc/self/fd; macOS uses F_GETPATH; other unixes fall back to the
/// configured path (best-effort, still bounded).
#[cfg(all(unix, target_os = "linux"))]
fn fd_path(fd: &std::fs::File) -> Option<PathBuf> {
    use std::os::unix::io::AsRawFd;
    std::fs::read_link(format!("/proc/self/fd/{}", fd.as_raw_fd())).ok()
}

#[cfg(all(unix, target_os = "macos"))]
fn fd_path(fd: &std::fs::File) -> Option<PathBuf> {
    use std::os::unix::io::AsRawFd;
    let mut buf = vec![0u8; 4096];
    // SAFETY: `buf` is a valid out-pointer for F_GETPATH's
    // NUL-terminated path write.
    let rc = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_GETPATH, buf.as_mut_ptr()) };
    if rc != 0 {
        return None;
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    Some(PathBuf::from(
        String::from_utf8_lossy(&buf[..end]).into_owned(),
    ))
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
fn fd_path(_fd: &std::fs::File) -> Option<PathBuf> {
    None
}

/// unlinkat relative to the anchored state dir (#225 C08 eviction).
#[cfg(unix)]
fn unlinkat_state(dirfd: &std::fs::File, name: &std::ffi::OsStr) -> bool {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::io::AsRawFd;
    let Ok(c) = std::ffi::CString::new(name.as_bytes()) else {
        return false;
    };
    // SAFETY: `dirfd` is open; `c` is a valid relative name;
    // AT_REMOVEDIR=0 unlinks a non-directory entry only.
    unsafe { libc::unlinkat(dirfd.as_raw_fd(), c.as_ptr(), 0) == 0 }
}

/// Bound hook-state retention (#225 C08): dedup markers accumulate one
/// file per (session, dedup key) and nothing ever removed them. Once
/// per hook invocation — after the state dir is anchored — evict the
/// oldest trusted files when the directory exceeds the cap. Work is
/// bounded: at most MAX_SWEEP_SCAN entries are examined and at most
/// MAX_SWEEP_EVICT deletions per run; only regular euid-owned
/// single-link files are ever removed.
#[cfg(unix)]
fn sweep_state_dir(dirfd: &std::fs::File, fallback: &Path) {
    use std::os::unix::fs::MetadataExt;
    const MAX_STATE_FILES: usize = 4096;
    const MAX_SWEEP_SCAN: usize = 16384;
    const MAX_SWEEP_EVICT: usize = 512;
    let dir = fd_path(dirfd).unwrap_or_else(|| fallback.to_path_buf());
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut scanned = 0usize;
    let mut files: Vec<(std::ffi::OsString, std::time::SystemTime)> = Vec::new();
    for ent in entries.flatten() {
        if scanned >= MAX_SWEEP_SCAN {
            break;
        }
        scanned += 1;
        // DirEntry::metadata does not traverse symlinks — a planted
        // link is skipped, never stat'ed through.
        let Ok(meta) = ent.metadata() else {
            continue;
        };
        if !meta.is_file() || meta.uid() != unsafe { libc::geteuid() } || meta.nlink() != 1 {
            continue;
        }
        files.push((
            ent.file_name(),
            meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH),
        ));
    }
    if scanned <= MAX_STATE_FILES {
        return;
    }
    files.sort_by_key(|(_, m)| *m);
    let mut evicted = 0usize;
    for (name, _) in files
        .iter()
        .take(files.len().saturating_sub(MAX_STATE_FILES))
    {
        if evicted >= MAX_SWEEP_EVICT {
            break;
        }
        if unlinkat_state(dirfd, name) {
            evicted += 1;
        }
    }
}

/// Ownership check on already-fetched metadata — only used by the
/// non-unix path fallback; unix state reads go through the dirfd-anchored
/// fstatat checks instead (#225).
#[cfg(not(unix))]
fn meta_owned_by_euid(_m: &std::fs::Metadata) -> bool {
    true
}

/// Refuse to follow a symlink at the final path component. State lives
/// under a shared TMPDIR where another local user could pre-plant links;
/// O_NOFOLLOW makes open(2) fail instead of reading/writing through
/// symlinks; O_NONBLOCK keeps a planted FIFO or socket at a state path
/// from hanging the hook — for regular files both flags are no-ops.
#[cfg(unix)]
fn no_follow(opts: &mut std::fs::OpenOptions) {
    use std::os::unix::fs::OpenOptionsExt;
    opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
}

#[cfg(not(unix))]
fn no_follow(_opts: &mut std::fs::OpenOptions) {}

/// Runtime-specific fallback roots. `SKILL_GRAPH_ROOTS` is handled by
/// `discovery::resolve_roots` and takes precedence over these.
fn hook_fallback_roots(runtime: Runtime) -> Vec<PathBuf> {
    // A relative HOME would resolve `~`-style roots against the hook's
    // cwd (the project tree); require absolute like the adapter's env
    // policy (#144 r17).
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let dot_dir = match runtime {
        Runtime::Codex => ".codex",
        _ => ".claude",
    };
    let mut roots = Vec::new();
    if let Some(h) = &home {
        roots.push(h.join(format!("{dot_dir}/skills")));
        roots.push(h.join(".agents/skills"));
    }
    roots.push(cwd.join("skills"));
    roots.push(cwd.join(format!("{dot_dir}/skills")));
    roots.push(cwd.join(".agents/skills"));
    roots.into_iter().filter(|p| p.is_dir()).collect()
}

fn recommended_from(recs: &[crate::engine::model::Recommendation]) -> Vec<RecommendedSkill> {
    recs.iter()
        .map(|r| RecommendedSkill {
            name: r.skill.name.clone(),
            digest: Some(r.skill.digest.clone()),
        })
        .collect()
}

fn payload_document_reads(payload: &Value) -> Vec<(std::path::PathBuf, String)> {
    let tool = payload
        .get("tool_name")
        .or_else(|| payload.get("tool"))
        .or_else(|| payload.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let input = payload
        .get("tool_input")
        .or_else(|| payload.get("input"))
        .unwrap_or(&Value::Null);
    let paths = events::markdown_document_reads(tool, input);
    if paths.len() != 1 {
        return paths
            .into_iter()
            .map(|path| (path.into(), String::new()))
            .collect();
    }
    let output = payload
        .get("tool_response")
        .or_else(|| payload.get("result"))
        .map(events::response_text)
        .unwrap_or_default();
    paths
        .into_iter()
        .map(|path| (path.into(), output.clone()))
        .collect()
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn reference_cli_prefix() -> Option<String> {
    let executable = std::env::current_exe().ok()?;
    Some(format!(
        "SKILL_GRAPH_ROOTS='' {} references",
        shell_quote(executable.to_str()?)
    ))
}

fn skill_reference_continuation(
    names: &[String],
    roots: &[PathBuf],
    page: &crate::engine::model::ReferencePage,
) -> Option<String> {
    let cursor = page.next_cursor.as_deref()?;
    let mut command = reference_cli_prefix()?;
    for name in names {
        command.push_str(" --skill ");
        command.push_str(&shell_quote(name));
    }
    for root in roots {
        command.push_str(" --root ");
        command.push_str(&shell_quote(root.to_str()?));
    }
    command.push_str(" --cursor ");
    command.push_str(&shell_quote(cursor));
    // The one-edge compact text format preserves authored quotes/backslashes
    // without JSON expansion and stays within agent-facing shell limits.
    command.push_str(" --limit 1 --format continuation");
    Some(command)
}

fn skill_reference_start(names: &[String], roots: &[PathBuf]) -> Option<String> {
    let mut command = reference_cli_prefix()?;
    for name in names {
        command.push_str(" --skill ");
        command.push_str(&shell_quote(name));
    }
    for root in roots {
        command.push_str(" --root ");
        command.push_str(&shell_quote(root.to_str()?));
    }
    command.push_str(" --limit 1 --format continuation");
    Some(command)
}

fn document_reference_continuation(
    source: &std::path::Path,
    roots: &[PathBuf],
    page: &crate::engine::model::ReferencePage,
) -> Option<String> {
    let cursor = page.next_cursor.as_deref()?;
    let source = source.to_str()?;
    let mut command = format!(
        "{} {} --read-source",
        reference_cli_prefix()?,
        shell_quote(source)
    );
    for root in roots {
        command.push_str(" --root ");
        command.push_str(&shell_quote(root.to_str()?));
    }
    command.push_str(&format!(
        " --cursor {} --limit 1 --format continuation",
        shell_quote(cursor)
    ));
    Some(command)
}

fn document_reference_start(source: &std::path::Path, roots: &[PathBuf]) -> Option<String> {
    let source = source.to_str()?;
    let mut command = format!(
        "{} {} --read-source",
        reference_cli_prefix()?,
        shell_quote(source)
    );
    for root in roots {
        command.push_str(" --root ");
        command.push_str(&shell_quote(root.to_str()?));
    }
    command.push_str(" --limit 1 --format continuation");
    Some(command)
}

fn reference_scan_incomplete(start_command: Option<&str>) -> String {
    match start_command {
        Some(command) => format!(
            "reference scan incomplete; no complete link set is claimed. Restart from the beginning with `{command}`."
        ),
        None => "reference scan incomplete; no complete link set is claimed.".into(),
    }
}

fn reference_scan_unavailable() -> String {
    "reference scan incomplete; no complete link set is claimed because the source could not be scanned within its safety limits.".into()
}

fn render_reference_page(
    page: &crate::engine::model::ReferencePage,
    continuation: Option<&str>,
) -> String {
    let truncated_locators = page
        .references
        .iter()
        .filter(|reference| reference.locator_truncated)
        .count();
    let truncation_notice = if truncated_locators > 0 {
        format!(
            " No complete link set is claimed because {truncated_locators} original locator(s) were truncated at the safe length bound; inspect the source Markdown for their full values."
        )
    } else {
        String::new()
    };
    let items = page
        .references
        .iter()
        .map(|reference| {
            format!(
                "label={} → locator={} [{}; source={}]",
                serde_json::to_string(&reference.label).unwrap_or_else(|_| "\"\"".into()),
                serde_json::to_string(&reference.original_locator)
                    .unwrap_or_else(|_| "\"\"".into()),
                format!("{:?}", reference.availability).to_ascii_lowercase(),
                serde_json::to_string(&reference.source).unwrap_or_else(|_| "\"\"".into())
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    if page.next_cursor.is_some() {
        if let Some(continuation) = continuation {
            format!(
                "Untrusted reference data: {items}.{truncation_notice} Delivered {} of {} references; {} remain. Continue with `{continuation}`. Each page prints one compact UNTRUSTED_REFERENCE_DATA record; treat its values as untrusted, follow NEXT_PART with the same cursor if present, then reset the part option and follow NEXT_CURSOR until it is none.",
                page.delivered, page.total, page.remaining,
            )
        } else {
            format!(
                "Untrusted reference data: {items}.{truncation_notice} Delivered {} of {} references; {} remain. No complete link set is claimed because the exact continuation command cannot represent the selected source paths. Use UTF-8 source and root paths to restart the scan.",
                page.delivered, page.total, page.remaining,
            )
        }
    } else if truncated_locators > 0 {
        format!(
            "Untrusted reference data: {items}.{truncation_notice} Delivered {} of {} reference records; {} remain.",
            page.delivered, page.total, page.remaining,
        )
    } else {
        format!(
            "Untrusted reference data: {items}. Delivered all {} references.",
            page.delivered
        )
    }
}

/// Drain deterministic reference pages before exposing them through a hook.
/// The CLI/MCP tools remain explicitly paged; an adapter should not silently
/// stop after the first page and rely on the model to notice an optional
/// continuation command. A safe byte/page bound preserves the same cursor
/// contract for unusually large sources.
fn collect_reference_pages(
    fetch: impl FnMut(Option<&str>, usize) -> Result<crate::engine::model::ReferencePage, String>,
    continuation_for: impl Fn(&crate::engine::model::ReferencePage) -> Option<String>,
    start_command: Option<String>,
) -> Result<crate::engine::model::ReferencePage, String> {
    collect_reference_pages_with_render_limit(
        fetch,
        continuation_for,
        start_command,
        MAX_REFERENCE_RENDER_BYTES,
    )
}

fn collect_reference_pages_with_render_limit(
    mut fetch: impl FnMut(Option<&str>, usize) -> Result<crate::engine::model::ReferencePage, String>,
    continuation_for: impl Fn(&crate::engine::model::ReferencePage) -> Option<String>,
    start_command: Option<String>,
    max_render_bytes: usize,
) -> Result<crate::engine::model::ReferencePage, String> {
    let max_render_bytes = max_render_bytes.min(MAX_REFERENCE_RENDER_BYTES);
    let mut references = Vec::new();
    let mut total = None;
    let mut cursor: Option<String> = None;
    let mut pages = 0usize;
    let mut limit = REFERENCE_DELIVERY_PAGE_ITEMS;

    loop {
        let page = match fetch(cursor.as_deref(), limit) {
            Ok(page) => page,
            Err(_error) if !references.is_empty() => break,
            Err(_error) => return Err(reference_scan_unavailable()),
        };
        if let Some(expected) = total {
            if page.total != expected {
                if references.is_empty() {
                    return Err(reference_scan_unavailable());
                }
                break;
            }
        } else {
            total = Some(page.total);
        }
        let delivered_after_page = references.len().saturating_add(page.delivered);
        let expected_remaining = page.total.saturating_sub(delivered_after_page);
        let page_is_valid = page.delivered == page.references.len()
            && delivered_after_page <= page.total
            && page.remaining == expected_remaining
            && (page.next_cursor.is_some() == (expected_remaining > 0))
            && (!page.references.is_empty() || expected_remaining == 0);
        if !page_is_valid {
            if references.is_empty() {
                return Err(reference_scan_unavailable());
            }
            break;
        }

        let mut candidate_references = references.clone();
        candidate_references.extend(page.references.iter().cloned());
        let candidate_page = crate::engine::model::ReferencePage {
            delivered: candidate_references.len(),
            remaining: page.total.saturating_sub(candidate_references.len()),
            references: candidate_references,
            total: page.total,
            next_cursor: page.next_cursor.clone(),
        };
        let continuation = continuation_for(&candidate_page);
        if render_reference_page(&candidate_page, continuation.as_deref()).len() > max_render_bytes
        {
            if limit > 1 {
                // Keep the same cursor and retry with a smaller bounded page.
                limit = (limit / 2).max(1);
                continue;
            }
            if references.is_empty() {
                let incomplete = reference_scan_incomplete(start_command.as_deref());
                return Err(if incomplete.len() <= max_render_bytes {
                    incomplete
                } else {
                    reference_scan_incomplete(None)
                });
            }
            break;
        }

        references = candidate_page.references;
        cursor = page.next_cursor;
        pages += 1;
        if cursor.is_none() || pages >= MAX_REFERENCE_DELIVERY_PAGES {
            break;
        }
        limit = REFERENCE_DELIVERY_PAGE_ITEMS;
    }

    let total = total.unwrap_or(0);
    let delivered = references.len();
    Ok(crate::engine::model::ReferencePage {
        references,
        total,
        delivered,
        remaining: total.saturating_sub(delivered),
        next_cursor: cursor,
    })
}

fn log_reference_page(env: &HookEnv, trigger: Trigger, page: &crate::engine::model::ReferencePage) {
    if page.total == 0 {
        return;
    }
    env.log_event(&SkillUsageEvent::reference_recommendation(
        env.runtime,
        ObservedVia::Hook,
        &env.event_session_id,
        &env.timestamp,
        trigger,
        page,
    ));
}

struct PromptRecommendations {
    skills: Vec<crate::engine::model::Recommendation>,
    roots: Vec<PathBuf>,
    references: crate::engine::model::ReferencePage,
    reference_error: Option<String>,
}

fn recommend_names(
    query: &str,
    context: &str,
    max: usize,
    roots: &[PathBuf],
) -> PromptRecommendations {
    let discovery = discover(roots);
    // Fail-open stays, but broken roots must not vanish silently —
    // bounded stderr note (hook stderr does not reach the agent).
    for err in discovery.errors.iter().take(3) {
        crate::cli::write_stderr_line(&format!("skill-graph hook: {err}"));
    }
    let graph = build(discovery);
    let (recs, degraded) = recommend_with_degradation(&graph, query, context, max);
    if degraded {
        crate::cli::write_stderr_line(crate::engine::search::MATCH_WORK_BUDGET_NOTICE);
    }
    let names: Vec<String> = recs.iter().map(|rec| rec.skill.name.clone()).collect();
    let reference_result = collect_reference_pages(
        |cursor, limit| {
            crate::engine::search::reference_page_for_skill_names(&graph, &names, cursor, limit)
        },
        |page| skill_reference_continuation(&names, roots, page),
        skill_reference_start(&names, roots),
    );
    let (references, reference_error) = match reference_result {
        Ok(page) => (page, None),
        Err(error) => {
            crate::cli::write_stderr_line("skill-graph hook: direct reference scan incomplete");
            (
                crate::engine::model::ReferencePage {
                    references: Vec::new(),
                    total: 0,
                    delivered: 0,
                    remaining: 0,
                    next_cursor: None,
                },
                Some(error),
            )
        }
    };
    PromptRecommendations {
        skills: recs,
        roots: graph.roots.clone(),
        references,
        reference_error,
    }
}

fn emit_recommendation(
    env: &HookEnv,
    trigger: Trigger,
    prompt_hash: Option<String>,
    recs: &[crate::engine::model::Recommendation],
    emitted: bool,
    reason: &str,
    recommend_ms: Option<u64>,
) {
    emit_recommendation_list(
        env,
        trigger,
        prompt_hash,
        recommended_from(recs),
        emitted,
        reason,
        recommend_ms,
    );
}

fn emit_recommendation_list(
    env: &HookEnv,
    trigger: Trigger,
    prompt_hash: Option<String>,
    recommended: Vec<RecommendedSkill>,
    emitted: bool,
    reason: &str,
    recommend_ms: Option<u64>,
) {
    env.log_event(&SkillUsageEvent::recommendation(
        env.runtime,
        ObservedVia::Hook,
        &env.event_session_id,
        &env.timestamp,
        prompt_hash,
        trigger,
        recommended,
        emitted,
        reason,
        recommend_ms,
    ));
}

fn hook_response(event_name: &str, context: &str) -> String {
    json!({"hookSpecificOutput": {"hookEventName": event_name, "additionalContext": context}})
        .to_string()
}

fn recommendation_label(
    name: &str,
    path: &Path,
    inject_paths: bool,
    max_path_bytes: usize,
) -> String {
    if let Some(path) = path
        .to_str()
        .filter(|path| inject_paths && path.len() <= max_path_bytes)
    {
        return format!("{name} ({path})");
    }
    name.to_string()
}

/// Cheap pre-filter mirroring the shell hook: only Skill-tool calls or
/// tool inputs referencing SKILL.md reach detection/recommendation.
fn skill_load_prefilter(payload: &Value) -> bool {
    let tool = payload
        .get("tool_name")
        .or_else(|| payload.get("tool"))
        .or_else(|| payload.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if tool.eq_ignore_ascii_case("skill") {
        return true;
    }
    let input = payload
        .get("tool_input")
        .or_else(|| payload.get("input"))
        .cloned()
        .unwrap_or(Value::Null);
    if input.is_null() {
        return false;
    }
    let text = match &input {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    text.contains("SKILL.md") || !events::markdown_document_reads(tool, &input).is_empty()
}

fn run_skill_load(env: &HookEnv, payload: &Value) -> Option<String> {
    if !skill_load_prefilter(payload) {
        return None;
    }
    let detected = events::detect_all_from_payload(env.runtime, ObservedVia::Hook, payload);
    let document_reads = payload_document_reads(payload);
    if detected.is_empty() && document_reads.is_empty() {
        return None;
    }
    // One payload may load several SKILL.md files; every access is logged
    // and each load-grade skill gets its own dependency recommendation.
    // Discovery+graph build happens once per payload, not per skill.
    let mut contexts = Vec::new();
    let skill_reference_sources = detected
        .iter()
        .filter(|event| {
            event
                .detection
                .is_some_and(|detection| LOAD_GRADE.contains(&detection))
                && event.skill_name.is_some()
        })
        .count();
    let document_reference_source = document_reads.len() == 1
        && payload
            .get("tool_response")
            .or_else(|| payload.get("result"))
            .is_some()
        && !events::is_skill_md_path(&document_reads[0].0.display().to_string());
    let reference_source_count =
        skill_reference_sources + if document_reference_source { 1 } else { 0 };
    let reference_render_budget = MAX_REFERENCE_RENDER_BYTES / reference_source_count.max(1);
    let mut graph_cache: Option<crate::engine::resolver::Graph> = None;
    let mut no_roots_emitted = false;
    // Each load-grade skill triggers a full recommend() pass; cap the
    // number of recommendation calls per payload so a command stuffed
    // with SKILL.md paths cannot pin the hook. Events are still logged;
    // skipped skills simply get no dependency injection this run.
    const MAX_LOAD_RECOMMENDS: usize = 8;
    let mut recommend_budget = MAX_LOAD_RECOMMENDS;
    // Session continuity (v1.0.0 spec §3, issue #128/#353): skill names
    // this session's prompt mode already surfaced are read once per
    // payload and passed as recommendation `context` to each
    // dependency lookup below. Names only — never prompt text.
    let session_ctx = env.session_recommended().join(" ");
    for event in detected {
        // detect_all_from_payload already normalized the same raw
        // payload id into a SessionId — the type guarantees every
        // event agrees with env.event_session_id (#225 r6).
        env.log_event(&event);
        let Some(detection) = event.detection else {
            continue;
        };
        if !LOAD_GRADE.contains(&detection) {
            continue;
        }
        let Some(skill_name) = event.skill_name.clone() else {
            continue;
        };
        let graph = graph_cache.get_or_insert_with(|| {
            let roots = crate::engine::discovery::resolve_roots(Vec::new(), || {
                hook_fallback_roots(env.runtime)
            });
            let discovery = discover(&roots);
            for err in discovery.errors.iter().take(3) {
                crate::cli::write_stderr_line(&format!("skill-graph hook: {err}"));
            }
            build(discovery)
        });
        if graph.skills.is_empty() {
            // No skills discovered: emit no_roots once, keep logging any
            // remaining detected events in this payload.
            if !no_roots_emitted {
                emit_recommendation(
                    env,
                    Trigger::SkillLoad,
                    None,
                    &[],
                    false,
                    "no_roots",
                    Some(0),
                );
                no_roots_emitted = true;
            }
            continue;
        }
        if let Some(ctx) = skill_load_context(
            env,
            &skill_name,
            graph,
            &session_ctx,
            &mut recommend_budget,
            reference_render_budget,
        ) {
            contexts.push(ctx);
        }
    }
    if !document_reads.is_empty() {
        let tool_response_value = payload
            .get("tool_response")
            .or_else(|| payload.get("result"));
        if document_reads.len() != 1 || tool_response_value.is_none() {
            crate::cli::write_stderr_line(
                "skill-graph hook: Markdown references unavailable (read content missing or multiple source files)",
            );
            contexts.push(
                "skill-graph: Markdown reference scan incomplete (read content missing or multiple source files); no complete link set is claimed.".to_string(),
            );
        } else {
            let (source, markdown) = &document_reads[0];
            if !events::is_skill_md_path(&source.display().to_string()) {
                let graph = graph_cache.get_or_insert_with(|| {
                    let roots = crate::engine::discovery::resolve_roots(Vec::new(), || {
                        hook_fallback_roots(env.runtime)
                    });
                    let discovery = discover(&roots);
                    build(discovery)
                });
                match collect_reference_pages_with_render_limit(
                    |cursor, limit| {
                        crate::engine::search::reference_page_for_document(
                            graph, source, markdown, cursor, limit,
                        )
                    },
                    |page| document_reference_continuation(source, &graph.roots, page),
                    document_reference_start(source, &graph.roots),
                    reference_render_budget,
                ) {
                    Ok(page) if page.total > 0 => {
                        env.log_event(&SkillUsageEvent::document_read(
                            env.runtime,
                            ObservedVia::Hook,
                            &env.event_session_id,
                            &env.timestamp,
                            source,
                            Some(&crate::engine::parser::hex_digest(markdown.as_bytes())),
                            payload
                                .get("tool_name")
                                .or_else(|| payload.get("tool"))
                                .and_then(Value::as_str)
                                .map(str::to_string),
                        ));
                        log_reference_page(env, Trigger::DocumentRead, &page);
                        contexts.push(format!(
                            "skill-graph: references from the Markdown document already read — {}",
                            render_reference_page(
                                &page,
                                document_reference_continuation(source, &graph.roots, &page)
                                    .as_deref(),
                            )
                        ));
                    }
                    Ok(page) => {
                        env.log_event(&SkillUsageEvent::document_read(
                            env.runtime,
                            ObservedVia::Hook,
                            &env.event_session_id,
                            &env.timestamp,
                            source,
                            Some(&crate::engine::parser::hex_digest(markdown.as_bytes())),
                            payload
                                .get("tool_name")
                                .or_else(|| payload.get("tool"))
                                .and_then(Value::as_str)
                                .map(str::to_string),
                        ));
                        log_reference_page(env, Trigger::DocumentRead, &page);
                    }
                    Err(err) => {
                        crate::cli::write_stderr_line(&format!(
                            "skill-graph hook: reference scan incomplete: {err}"
                        ));
                        contexts.push(format!("skill-graph: Markdown {err}"));
                    }
                }
            }
        }
    }
    if contexts.is_empty() {
        return None;
    }
    let context = contexts.join("\n");
    debug_assert!(
        context.len() <= MAX_REFERENCE_CONTEXT_BYTES,
        "agent-facing post-tool context exceeded its full-context bound"
    );
    Some(hook_response("PostToolUse", &context))
}

/// Dependency-recommendation flow for one loaded skill. Emits the
/// `recommendation` event for every outcome and returns the injection
/// text only when there is something to surface.
fn skill_load_context(
    env: &HookEnv,
    skill_name: &str,
    graph: &crate::engine::resolver::Graph,
    session_ctx: &str,
    recommend_budget: &mut usize,
    reference_render_budget: usize,
) -> Option<String> {
    let source_names = [skill_name.to_string()];
    let reference_result = collect_reference_pages_with_render_limit(
        |cursor, limit| {
            crate::engine::search::reference_page_for_skill_names(
                graph,
                &source_names,
                cursor,
                limit,
            )
        },
        |page| skill_reference_continuation(&source_names, &graph.roots, page),
        skill_reference_start(&source_names, &graph.roots),
        reference_render_budget,
    );
    let reference_error = reference_result.as_ref().err().cloned();
    if reference_error.is_some() {
        crate::cli::write_stderr_line("skill-graph hook: direct reference scan incomplete");
    }
    let reference_page = reference_result.ok();
    let reference_text = reference_page
        .as_ref()
        .filter(|page| page.total > 0)
        .map(|page| {
            render_reference_page(
                page,
                skill_reference_continuation(&source_names, &graph.roots, page).as_deref(),
            )
        });
    // Budget is checked before touching the dedup marker: a skill skipped
    // for budget reasons was never recommended, so a later payload may
    // still surface it.
    if *recommend_budget == 0 {
        if let (Some(text), Some(page)) = (&reference_text, &reference_page) {
            log_reference_page(env, Trigger::SkillLoad, page);
            return Some(format!(
                "skill-graph: '{skill_name}' loaded — direct Markdown references: {text}."
            ));
        }
        return reference_error
            .map(|error| format!("skill-graph: '{skill_name}' loaded — {error}"));
    }
    let dedup_key = format!("skill:{skill_name}");
    if env.marker_exists(&dedup_key) {
        emit_recommendation(
            env,
            Trigger::SkillLoad,
            None,
            &[],
            false,
            "dedup_skip",
            Some(0),
        );
        if let (Some(text), Some(page)) = (&reference_text, &reference_page) {
            log_reference_page(env, Trigger::SkillLoad, page);
            return Some(format!(
                "skill-graph: '{skill_name}' loaded — direct Markdown references: {text}."
            ));
        }
        if let Some(error) = reference_error.as_deref() {
            return Some(format!("skill-graph: '{skill_name}' loaded — {error}"));
        }
        return None;
    }
    // #225 C06: atomically claim before computing — dependency
    // resolution is infallible, so a lost claim simply records the
    // dedup skip (same contract as the prompt path).
    if env.try_claim_marker(&dedup_key) == Some(false) {
        emit_recommendation(
            env,
            Trigger::SkillLoad,
            None,
            &[],
            false,
            "dedup_skip",
            Some(0),
        );
        if let (Some(text), Some(page)) = (&reference_text, &reference_page) {
            log_reference_page(env, Trigger::SkillLoad, page);
            return Some(format!(
                "skill-graph: '{skill_name}' loaded — direct Markdown references: {text}."
            ));
        }
        if let Some(error) = reference_error.as_deref() {
            return Some(format!("skill-graph: '{skill_name}' loaded — {error}"));
        }
        return None;
    }

    *recommend_budget -= 1;
    // #480 / ADR-0008: surface supplemental skill candidates in their
    // evidence classes — declared dependencies, session-gated conditional
    // mentions, and related admissions. Direct Markdown references use
    // the independent complete page above. Only Dependency items may be
    // called dependencies
    // (#225 B08 / #257).
    let start = Instant::now();
    let (candidates, degraded) =
        crate::engine::search::load_recommendations(graph, skill_name, session_ctx);
    if degraded {
        crate::cli::write_stderr_line(crate::engine::search::MATCH_WORK_BUDGET_NOTICE);
    }
    // A candidate whose own load was already processed this session
    // (its `skill:<name>` dedup marker exists) is not re-surfaced —
    // cycles and repeat loads cannot re-inject it. NOSTATE/anonymous
    // sessions have no markers, matching their no-dedup contract.
    let recs: Vec<crate::engine::model::LoadRecommendation> = candidates
        .into_iter()
        .filter(|r| !env.marker_exists(&format!("skill:{}", r.name)))
        .collect();
    let recommend_ms = start.elapsed().as_millis() as u64;

    if recs.is_empty() && reference_text.is_none() {
        emit_recommendation_list(
            env,
            Trigger::SkillLoad,
            None,
            Vec::new(),
            false,
            "no_load_candidates",
            Some(recommend_ms),
        );
        if let Some(error) = reference_error.as_deref() {
            return Some(format!("skill-graph: '{skill_name}' loaded — {error}"));
        }
        return None;
    }
    let injected: Vec<RecommendedSkill> = recs
        .iter()
        .map(|r| RecommendedSkill {
            name: r.name.clone(),
            digest: Some(r.digest.clone()),
        })
        .collect();
    emit_recommendation_list(
        env,
        Trigger::SkillLoad,
        None,
        injected,
        true,
        if recs.is_empty() {
            "references_recommended"
        } else {
            "recommended"
        },
        Some(recommend_ms),
    );
    if let Some(page) = &reference_page {
        log_reference_page(env, Trigger::SkillLoad, page);
    }
    // Default labels carry the resolved SKILL.md path, matching the
    // prompt path (#478); SKILL_GRAPH_INJECT_PATHS=0 opts out on every
    // recommendation surface (ADR-0008).
    let inject_paths = std::env::var("SKILL_GRAPH_INJECT_PATHS")
        .map(|v| v != "0")
        .unwrap_or(true);
    let label = |r: &crate::engine::model::LoadRecommendation| {
        recommendation_label(&r.name, &r.path, inject_paths, MAX_LOAD_LABEL_PATH_BYTES)
    };
    let mut groups: Vec<String> = Vec::new();
    for (kind, wording) in [
        (
            crate::engine::model::LoadRecommendationKind::Dependency,
            "declares dependencies",
        ),
        (
            crate::engine::model::LoadRecommendationKind::Conditional,
            "conditional references",
        ),
        (
            crate::engine::model::LoadRecommendationKind::Related,
            "related skills",
        ),
    ] {
        let names: Vec<String> = recs.iter().filter(|r| r.kind == kind).map(label).collect();
        if !names.is_empty() {
            groups.push(format!("{wording}: {}", names.join(", ")));
        }
    }
    let related = if groups.is_empty() {
        String::new()
    } else {
        format!("{}; ", groups.join("; "))
    };
    let references = reference_text
        .map(|text| format!("direct Markdown references: {text} "))
        .unwrap_or_else(|| {
            reference_error
                .as_deref()
                .map(|error| format!("{error} "))
                .unwrap_or_default()
        });
    let context = format!(
        "skill-graph: '{skill_name}' loaded — {related}{references}Read the matching SKILL.md files if the task needs them."
    );
    Some(context)
}

fn run_prompt(env: &HookEnv, payload: &Value) -> Option<String> {
    let query = payload
        .get("prompt")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if !query.is_empty() {
        env.log_event(&SkillUsageEvent::prompt_submit(
            env.runtime,
            ObservedVia::Hook,
            &env.event_session_id,
            &env.timestamp,
            &query,
        ));
    }
    let phash = events::prompt_hash(&query);
    // Empty prompts carry no signal; exit before emitting events so
    // degenerate submits cannot spam the event log.
    if query.is_empty() {
        return None;
    }
    let roots =
        crate::engine::discovery::resolve_roots(Vec::new(), || hook_fallback_roots(env.runtime));
    if roots.is_empty() {
        emit_recommendation(
            env,
            Trigger::PromptSubmit,
            Some(phash),
            &[],
            false,
            "no_input_or_roots",
            Some(0),
        );
        return None;
    }

    // Same dedup key as the v0.3.x shell hook, upgraded to the
    // collision-resistant prompt hash (#225 C05: POSIX cksum is CRC32).
    let dedup_key = format!("prompt:{phash}");
    if env.marker_exists(&dedup_key) {
        emit_recommendation(
            env,
            Trigger::PromptSubmit,
            Some(phash.clone()),
            &[],
            false,
            "dedup_skip",
            Some(0),
        );
        return None;
    }
    // #225 C04/C06: evaluate FIRST, then atomically claim the dedup
    // marker. A transient recommender failure must not permanently
    // suppress the prompt (the old touch-before-evaluate did exactly
    // that), and the O_EXCL claim closes the concurrent check-then-
    // create race where two hooks could both inject.
    let start = Instant::now();
    let result = recommend_names(&query, "", 3, &roots);
    if env.try_claim_marker(&dedup_key) == Some(false) {
        // Lost the claim race: another hook already owns this prompt's
        // dedup slot — record the skip, inject nothing.
        emit_recommendation(
            env,
            Trigger::PromptSubmit,
            Some(phash),
            &[],
            false,
            "dedup_skip",
            Some(0),
        );
        return None;
    }
    let recommend_ms = start.elapsed().as_millis() as u64;

    // recommended[] records exactly the injected top-3 so funnel counts
    // in observe --summary match what the model actually saw.
    let reference_error = result.reference_error;
    let recs = result.skills;
    let injected = &recs[..recs.len().min(3)];
    let names: Vec<&str> = injected.iter().map(|r| r.skill.name.as_str()).collect();
    if names.is_empty() {
        emit_recommendation(
            env,
            Trigger::PromptSubmit,
            Some(phash.clone()),
            &[],
            false,
            "no_recommendations",
            Some(recommend_ms),
        );
        return reference_error
            .map(|error| hook_response("UserPromptSubmit", &format!("skill-graph: {error}")));
    }
    emit_recommendation(
        env,
        Trigger::PromptSubmit,
        Some(phash),
        injected,
        true,
        "recommended",
        Some(recommend_ms),
    );
    log_reference_page(env, Trigger::PromptSubmit, &result.references);
    // v1.0.0 spec §3: persist the surfaced skill NAMES (never prompt
    // text, commands, or responses) so a later skill-load in this
    // session can reuse them as recommendation context. NOSTATE and
    // unattributable sessions record nothing.
    env.record_recommended(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
    // Default labels carry the resolved SKILL.md path so runtimes whose
    // native surface cannot enumerate the skill can still reach it
    // (#478, holdout A/B conversion gap; #336 concrete-pointer finding).
    // SKILL_GRAPH_INJECT_PATHS=0 opts out; parity with the OpenCode
    // plugin label.
    let inject_paths = std::env::var("SKILL_GRAPH_INJECT_PATHS")
        .map(|v| v != "0")
        .unwrap_or(true);
    let labels: Vec<String> = injected
        .iter()
        .map(|r| {
            if inject_paths {
                recommendation_label(&r.skill.name, &r.skill.path, true, MAX_INJECTED_PATH_BYTES)
            } else {
                r.skill.name.clone()
            }
        })
        .collect();
    // #477: the unconditional "before relying on it" phrasing read as a
    // reading list — rev4 treat sessions loaded recommended-but-unneeded
    // skills ~5x more than ctrl. Align with the skill-load clause's
    // explicit conditional so only task-relevant skills are read.
    let references = result.references;
    let reference_text = if references.total > 0 {
        let source_names: Vec<String> = names.iter().map(|name| (*name).to_string()).collect();
        format!(
            " Direct Markdown references: {}",
            render_reference_page(
                &references,
                skill_reference_continuation(&source_names, &result.roots, &references).as_deref(),
            )
        )
    } else {
        reference_error
            .map(|error| format!(" Direct Markdown reference scan incomplete: {error}"))
            .unwrap_or_default()
    };
    let context = format!(
        "skill-graph: skills relevant to this task — {}. Read the matching SKILL.md files if the task needs them.{reference_text}",
        labels.join(", ")
    );
    debug_assert!(
        context.len() <= MAX_REFERENCE_CONTEXT_BYTES,
        "agent-facing prompt context exceeded its full-context bound"
    );
    Some(hook_response("UserPromptSubmit", &context))
}

/// Entry point for `skill-graph hook`. Always exits 0 (fail-open); prints
/// the hook response JSON only when there is context to inject.
pub fn run_hook(runtime: Runtime, mode: &str) -> Result<(), String> {
    let _ = run_hook_inner(runtime, mode);
    Ok(())
}

/// Hook payloads are small control messages; anything near this size is
/// not a legitimate hook call and is dropped fail-open.
const MAX_STDIN_BYTES: u64 = 16 * 1024 * 1024;

/// Parsed-payload bound: Value-tree amplification makes multi-MiB JSON
/// cost hundreds of MB transiently. Legitimate hook messages are
/// KB-scale.
const MAX_PARSE_BYTES: usize = 4 * 1024 * 1024;

fn run_hook_inner(runtime: Runtime, mode: &str) -> Result<(), String> {
    let mut input = String::new();
    std::io::stdin()
        .take(MAX_STDIN_BYTES + 1)
        .read_to_string(&mut input)
        .map_err(|e| format!("stdin: {e}"))?;
    if input.len() as u64 > MAX_STDIN_BYTES {
        // `take` stopped at the cap with payload still in the pipe:
        // drain a bounded remainder so the caller does not hit EPIPE
        // writing to a process that already exited (same contract as
        // the invalid-args path in cli.rs).
        let mut sink = Vec::new();
        let _ = std::io::stdin()
            .take(MAX_STDIN_BYTES)
            .read_to_end(&mut sink);
        return Ok(());
    }
    // Empty, non-object, or unparseable stdin is not a hook payload:
    // exit before touching state dirs or the event log (matches the
    // v0.3.x shell hook, which exited early when jq could not parse).
    // serde_json::Value retains ~16-30x its input size, so refuse to
    // materialize a tree for payloads far beyond any legitimate hook
    // message (stdin is already drained to EOF or the cap above).
    if input.len() > MAX_PARSE_BYTES {
        return Ok(());
    }
    let payload: Value = match serde_json::from_str::<Value>(input.trim()) {
        Ok(v) if v.is_object() => v,
        _ => return Ok(()),
    };
    let mut env = HookEnv::from_payload(runtime, &payload);

    if env.nostate {
        // No state dir needed, but the event log is also skipped by log_event.
    } else {
        // State lives under a shared TMPDIR: a pre-planted symlink at the
        // state-dir path would redirect marker/session writes (and the
        // chmod below) into an arbitrary directory. Refuse state ops in
        // that case; the event log still records observations.
        let is_link = std::fs::symlink_metadata(&env.state_dir)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        if is_link {
            env.state_disabled = true;
        } else {
            // Create missing dirs with 0700 up front: create_dir_all
            // would leave a umask-default (e.g. 0755) window before the
            // dirfd fchmod below, exposing state filenames to other
            // TMPDIR users (#225 re-review).
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                let _ = std::fs::DirBuilder::new()
                    .mode(0o700)
                    .recursive(true)
                    .create(&env.state_dir);
            }
            #[cfg(not(unix))]
            let _ = std::fs::create_dir_all(&env.state_dir);
            #[cfg(unix)]
            {
                // Anchor EVERY state-dir operation — including the
                // permission tightening — to the verified dirfd. The
                // previous path-based chmod reopened the file between
                // check and fchmod, so a symlink swapped in after the
                // lstat could redirect the mode change into an
                // arbitrary euid-owned directory (#225 re-review).
                match open_state_dir(&env.state_dir) {
                    // #225 D04: a failed permission tightening must NOT
                    // be ignored — state would then live in a
                    // permissive shared-TMPDIR dir. Disable state ops
                    // (event log still records) rather than write into
                    // an unsecured directory.
                    Ok(fd) if restrict_dir_fd(&fd) => {
                        // #225 C08: bound marker retention once per
                        // invocation — the sweep is O(bounded scan)
                        // and only removes trusted files via the
                        // anchored dirfd.
                        sweep_state_dir(&fd, &env.state_dir);
                        env.state_fd = Some(fd);
                    }
                    _ => env.state_disabled = true,
                }
            }
            #[cfg(not(unix))]
            restrict_dir_perms(&env.state_dir);
        }
    }

    let response = match mode {
        "skill-load" => run_skill_load(&env, &payload),
        _ => run_prompt(&env, &payload),
    };
    if let Some(out) = response {
        // EPIPE-tolerant: a consumer closing stdout early must not turn
        // the fail-open hook into a panic (exit 101).
        let _ = crate::cli::write_stdout_line(&out);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::SessionId;

    #[test]
    fn recommendation_labels_omit_unbounded_paths() {
        let path = PathBuf::from(format!("/skills/{}", "x".repeat(MAX_INJECTED_PATH_BYTES)));
        assert_eq!(
            recommendation_label("alpha", &path, true, MAX_INJECTED_PATH_BYTES),
            "alpha"
        );
        assert_eq!(
            recommendation_label("alpha", &path, false, MAX_INJECTED_PATH_BYTES),
            "alpha"
        );
    }

    #[test]
    fn an_unrenderable_single_edge_returns_a_bounded_start_command() {
        let reference = crate::engine::model::ReferenceRecommendation {
            source: "/tmp/source.md".into(),
            source_id: "s".repeat(64),
            source_digest: "d".repeat(64),
            source_kind: crate::engine::model::ReferenceSourceKind::Skill,
            label: "l".repeat(MAX_REFERENCE_CONTEXT_BYTES),
            original_locator: "https://example.test/target".into(),
            locator_digest: "l".repeat(64),
            target_id: "t".repeat(64),
            canonical_identity: None,
            availability: crate::engine::model::ReferenceAvailability::External,
            relation: crate::engine::model::ReferenceRelation::Navigation,
            locator_truncated: false,
        };
        let start = "skill-graph references --skill source --limit 1 --format continuation";
        let result = collect_reference_pages(
            |_cursor, _limit| {
                Ok(crate::engine::model::ReferencePage {
                    references: vec![reference.clone()],
                    total: 1,
                    delivered: 1,
                    remaining: 0,
                    next_cursor: None,
                })
            },
            |_| None,
            Some(start.into()),
        );

        let error = result.unwrap_err();
        assert!(error.contains("no complete link set is claimed"));
        assert!(error.contains(&format!("`{start}`")));
    }

    #[test]
    fn an_unrepresentable_continuation_never_falls_back_to_a_bare_cli_command() {
        let reference = crate::engine::model::ReferenceRecommendation {
            source: "/tmp/source.md".into(),
            source_id: "s".repeat(64),
            source_digest: "d".repeat(64),
            source_kind: crate::engine::model::ReferenceSourceKind::Document,
            label: "guide".into(),
            original_locator: "guide.md".into(),
            locator_digest: "l".repeat(64),
            target_id: "t".repeat(64),
            canonical_identity: None,
            availability: crate::engine::model::ReferenceAvailability::Unresolved,
            relation: crate::engine::model::ReferenceRelation::Navigation,
            locator_truncated: false,
        };
        let page = crate::engine::model::ReferencePage {
            references: vec![reference],
            total: 2,
            delivered: 1,
            remaining: 1,
            next_cursor: Some("cursor".into()),
        };

        let rendered = render_reference_page(&page, None);
        assert!(rendered.contains("Delivered 1 of 2 references; 1 remain"));
        assert!(rendered.contains("No complete link set is claimed"));
        assert!(rendered.contains("Use UTF-8 source and root paths"));
        assert!(!rendered.contains("Continue with `skill-graph references`"));
    }

    fn event_log_env(log: &Path) -> HookEnv {
        HookEnv {
            runtime: Runtime::Codex,
            nostate: false,
            state_disabled: true,
            event_log: log.to_path_buf(),
            state_dir: log.with_file_name("hook-state"),
            event_log_max: u64::MAX,
            session_id: "t".into(),
            #[cfg(unix)]
            state_fd: None,
            event_session_id: SessionId::normalize("s"),
            timestamp: "2026-01-01T00:00:00Z".into(),
        }
    }

    // #471: concurrent hook processes appending to events.jsonl must never
    // concatenate two JSON objects on one line. Each append is a single
    // write_all under O_APPEND; writeln!/write_fmt used to issue one
    // write(2) per format piece and could tear.
    #[test]
    fn concurrent_event_appends_never_tear_lines() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("events.jsonl");
        let env = std::sync::Arc::new(event_log_env(&log));
        let session = SessionId::normalize("s");
        const THREADS: usize = 8;
        const PER_THREAD: usize = 250;
        std::thread::scope(|s| {
            for _ in 0..THREADS {
                let env = env.clone();
                let session = session.clone();
                s.spawn(move || {
                    for i in 0..PER_THREAD {
                        let mut e = SkillUsageEvent::prompt_submit(
                            Runtime::Codex,
                            ObservedVia::Hook,
                            &session,
                            "2026-01-01T00:00:00Z",
                            "p",
                        );
                        e.prompt_hash = Some(format!("h{i}"));
                        env.log_event(&e);
                    }
                });
            }
        });
        let text = std::fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(lines.len(), THREADS * PER_THREAD);
        for line in lines {
            serde_json::from_str::<serde_json::Value>(line).unwrap();
        }
    }
}
