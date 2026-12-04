#[cfg(unix)]
use crate::error::Result;
use std::fs::Metadata;
#[cfg(unix)]
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const PROJECT_STATE_DIR: &str = ".clickhouse";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectRootKind {
    /// Selected by a `.clickhouse/` marker in `cwd` or a qualifying ancestor.
    Marked,
    /// No marker found; `cwd` acts as root (state-creating commands create `.clickhouse/` here).
    Unmarked,
    /// Explicitly named by [`PROJECT_DIR_ENV`]; bypasses discovery whether or not `.clickhouse/` exists.
    Override,
}

/// Explicit project-root override, bypassing `.clickhouse/` discovery.
pub const PROJECT_DIR_ENV: &str = "CLICKHOUSECTL_PROJECT_DIR";

/// Wrapped inside `io::Error` by [`project_root`] so `?` propagates cleanly and
/// `From<io::Error> for Error` splits it into `Error::InvalidProjectDir`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{PROJECT_DIR_ENV}={value} {reason}; set it to an existing project directory or unset it")]
pub struct ProjectDirOverrideError {
    pub value: String,
    pub reason: ProjectDirOverrideReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectDirOverrideReason {
    Missing,
    NotADirectory,
    HomeDirectory,
}

impl std::fmt::Display for ProjectDirOverrideReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Missing => "does not exist",
            Self::NotADirectory => "is not a directory",
            Self::HomeDirectory => {
                "is the home directory, whose .clickhouse/ is global, not a project"
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRoot {
    /// Canonical directory containing (or that will contain) `.clickhouse/`.
    pub dir: PathBuf,
    pub kind: ProjectRootKind,
}

impl ProjectRoot {
    /// True when selected by a `.clickhouse/` marker or [`PROJECT_DIR_ENV`];
    /// false only when falling back to an unmarked `cwd`.
    #[cfg(unix)]
    pub fn is_marked(&self) -> bool {
        self.kind != ProjectRootKind::Unmarked
    }

    pub fn state_dir(&self) -> PathBuf {
        self.dir.join(PROJECT_STATE_DIR)
    }
}

/// Discover the nearest `.clickhouse/` project root for `cwd`.
///
/// `cwd`'s own `.clickhouse/` always wins (even when `cwd == home`). Ancestors
/// are walked below `home` only (`~/.clickhouse` is global, never an ancestor
/// project) and must be real non-symlink directories satisfying `owned` so
/// markers planted in shared parents like `/tmp` are ignored. `cwd` and `home`
/// must be canonical.
pub fn discover_project_root(
    cwd: &Path,
    home: Option<&Path>,
    owned: impl Fn(&Path, &Metadata) -> bool,
) -> ProjectRoot {
    let marked = |dir: &Path| ProjectRoot {
        dir: dir.to_path_buf(),
        kind: ProjectRootKind::Marked,
    };
    if cwd.join(PROJECT_STATE_DIR).is_dir() {
        return marked(cwd);
    }
    if Some(cwd) != home {
        for ancestor in cwd.ancestors().skip(1) {
            if Some(ancestor) == home {
                break;
            }
            let marker = ancestor.join(PROJECT_STATE_DIR);
            if let Ok(metadata) = std::fs::symlink_metadata(&marker)
                && metadata.is_dir()
                && owned(&marker, &metadata)
            {
                return marked(ancestor);
            }
        }
    }
    ProjectRoot {
        dir: cwd.to_path_buf(),
        kind: ProjectRootKind::Unmarked,
    }
}

#[cfg(unix)]
fn owned_by_current_user(_path: &Path, metadata: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: geteuid has no preconditions and cannot fail.
    metadata.uid() == unsafe { libc::geteuid() }
}

/// Discovery walks up to the filesystem root when `cwd` is outside home, and
/// shared ancestors such as `C:\` let any user create a `.clickhouse/`, so a
/// marker must be owned by this process's user. A marker owned by the built-in
/// Administrators group also counts while this token is an enabled member,
/// because an elevated process creates directories with that owner (git's
/// `safe.directory` check does the same). Any API failure counts as not owned.
#[cfg(windows)]
fn owned_by_current_user(path: &Path, _metadata: &Metadata) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LocalFree};
    use windows_sys::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
    use windows_sys::Win32::Security::{OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID};

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut owner: PSID = null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `wide` is NUL-terminated and outlives the call; `owner` and
    // `descriptor` are valid out-pointers, and the group/DACL/SACL outputs
    // may be null because only OWNER_SECURITY_INFORMATION is requested.
    let status = unsafe {
        GetNamedSecurityInfoW(
            wide.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    if status != ERROR_SUCCESS {
        return false;
    }
    // `owner` points into `descriptor`, so it is only used before the free.
    let owned = !owner.is_null()
        && (windows_owner::is_current_user(owner) || windows_owner::is_admin_group(owner));
    // SAFETY: `descriptor` was allocated by GetNamedSecurityInfoW, whose
    // documentation requires LocalFree; it is freed exactly once.
    unsafe { LocalFree(descriptor) };
    owned
}

#[cfg(windows)]
mod windows_owner {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        CheckTokenMembership, EqualSid, GetTokenInformation, IsWellKnownSid, PSID, TOKEN_QUERY,
        TOKEN_USER, TokenUser, WinBuiltinAdministratorsSid,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// True when `sid` is the user SID of this process's token.
    pub(super) fn is_current_user(sid: PSID) -> bool {
        let mut token: HANDLE = null_mut();
        // SAFETY: GetCurrentProcess returns a pseudo-handle that needs no
        // closing; `token` is a valid out-pointer.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return false;
        }
        // A TOKEN_USER followed by its SID (at most SECURITY_MAX_SID_SIZE,
        // 68 bytes) fits in 128 bytes; u64 elements align it for TOKEN_USER.
        let mut buffer = [0u64; 16];
        let mut length = 0u32;
        // SAFETY: `token` is open with TOKEN_QUERY; `buffer` is writable for
        // the length passed; `length` is a valid out-pointer.
        let queried = unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                buffer.as_mut_ptr().cast(),
                std::mem::size_of_val(&buffer) as u32,
                &mut length,
            )
        } != 0;
        // SAFETY: `token` was opened above and is closed exactly once; the
        // queried TOKEN_USER is a copy in `buffer` and does not borrow it.
        unsafe { CloseHandle(token) };
        if !queried {
            return false;
        }
        // SAFETY: on success `buffer` starts with an aligned TOKEN_USER whose
        // SID points into `buffer`, which is still alive; `sid` is valid.
        unsafe { EqualSid((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid, sid) != 0 }
    }

    /// True when `sid` is BUILTIN\Administrators and this thread's effective
    /// token has that group enabled (an elevated administrator).
    pub(super) fn is_admin_group(sid: PSID) -> bool {
        // SAFETY: `sid` is a valid SID read from a security descriptor.
        if unsafe { IsWellKnownSid(sid, WinBuiltinAdministratorsSid) } == 0 {
            return false;
        }
        let mut member = 0;
        // SAFETY: a null token handle checks the calling thread's effective
        // token; `sid` is valid and `member` is a valid out-pointer.
        let checked = unsafe { CheckTokenMembership(null_mut(), sid, &mut member) } != 0;
        checked && member != 0
    }
}

/// Without a way to read a directory's owner, no discovered ancestor marker is trusted.
#[cfg(not(any(unix, windows)))]
fn owned_by_current_user(_path: &Path, _metadata: &Metadata) -> bool {
    false
}

/// Resolve [`PROJECT_DIR_ENV`] against `cwd` (must be an existing directory
/// other than canonical `home`). Ownership and symlinks are not checked since
/// the path was named explicitly rather than discovered from an ancestor.
pub fn override_project_root(
    value: Option<&std::ffi::OsStr>,
    cwd: &Path,
    home: Option<&Path>,
) -> std::io::Result<Option<ProjectRoot>> {
    let Some(value) = value.filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let refuse = |reason| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            ProjectDirOverrideError {
                value: value.to_string_lossy().into_owned(),
                reason,
            },
        )
    };
    let dir = cwd
        .join(value)
        .canonicalize()
        .map_err(|_| refuse(ProjectDirOverrideReason::Missing))?;
    if !dir.is_dir() {
        return Err(refuse(ProjectDirOverrideReason::NotADirectory));
    }
    if Some(dir.as_path()) == home {
        return Err(refuse(ProjectDirOverrideReason::HomeDirectory));
    }
    Ok(Some(ProjectRoot {
        dir,
        kind: ProjectRootKind::Override,
    }))
}

fn resolve_project_root(
    value: Option<&std::ffi::OsStr>,
    cwd: &Path,
    home: Option<&Path>,
    owned: impl Fn(&Path, &Metadata) -> bool,
) -> std::io::Result<ProjectRoot> {
    match override_project_root(value, cwd, home)? {
        Some(root) => Ok(root),
        None => Ok(discover_project_root(cwd, home, owned)),
    }
}

static PROJECT_ROOT: OnceLock<ProjectRoot> = OnceLock::new();

/// Cached per-process project root so a concurrent `local init` in an
/// ancestor cannot shift state mid-command. Invalid [`PROJECT_DIR_ENV`] values
/// are never cached.
///
/// Discovery runs on `std` canonical paths (verbatim `\\?\` on Windows, so
/// every comparison and the ownership check see one form); the cached `dir` is
/// then [`dunce::simplified`] because it reaches user-facing output. On Unix
/// simplification is the identity.
pub fn project_root() -> std::io::Result<&'static ProjectRoot> {
    if let Some(root) = PROJECT_ROOT.get() {
        return Ok(root);
    }
    let cwd = std::env::current_dir()?.canonicalize()?;
    let home = canonical_home();
    let mut root = resolve_project_root(
        std::env::var_os(PROJECT_DIR_ENV).as_deref(),
        &cwd,
        home.as_deref(),
        owned_by_current_user,
    )?;
    root.dir = dunce::simplified(&root.dir).to_path_buf();
    Ok(PROJECT_ROOT.get_or_init(|| root))
}

fn canonical_home() -> Option<PathBuf> {
    crate::paths::home_dir()
        .ok()
        .and_then(|home| home.canonicalize().ok())
}

/// True when the project root is `home` itself (where `.clickhouse/` is global).
pub fn project_root_is_home() -> std::io::Result<bool> {
    let root = project_root()?;
    Ok(canonical_home().is_some_and(|home| root.dir == dunce::simplified(&home)))
}

pub fn local_dir() -> std::io::Result<PathBuf> {
    Ok(project_root()?.state_dir())
}

/// Enclosing ancestor project if `local init` would create a nested project in
/// `cwd` (always `None` under [`PROJECT_DIR_ENV`]).
#[cfg(unix)]
pub fn enclosing_project() -> Result<Option<PathBuf>> {
    let root = project_root()?;
    let cwd = dunce::canonicalize(std::env::current_dir()?)?;
    Ok((root.kind == ProjectRootKind::Marked && root.dir != cwd).then(|| root.dir.clone()))
}

/// Target for `local init`: [`PROJECT_DIR_ENV`] when set, otherwise `cwd`.
#[cfg(unix)]
pub fn init_dir() -> Result<PathBuf> {
    let root = project_root()?;
    if root.kind == ProjectRootKind::Override {
        return Ok(root.dir.clone());
    }
    Ok(std::env::current_dir()?)
}

/// Created paths returned to the caller; `init()` itself prints nothing.
#[cfg(unix)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InitResult {
    pub clickhouse_dir_created: bool,
    pub runtime_gitignore_created: bool,
    pub clickhouse_scaffold_created: bool,
    pub postgres_scaffold_created: bool,
}

#[cfg(unix)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RuntimeIgnoreResult {
    pub directory_created: bool,
    pub gitignore_created: bool,
}

/// Create `.clickhouse/.gitignore` with `create_new(true)` so existing or
/// concurrently created custom ignore files are never overwritten.
#[cfg(unix)]
pub fn ensure_runtime_gitignore() -> Result<RuntimeIgnoreResult> {
    ensure_runtime_gitignore_in(&local_dir()?)
}

#[cfg(unix)]
fn ensure_runtime_gitignore_in(dir: &Path) -> Result<RuntimeIgnoreResult> {
    let directory_created = !dir.exists();
    std::fs::create_dir_all(dir)?;

    let gitignore = dir.join(".gitignore");
    let gitignore_created = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&gitignore)
    {
        Ok(mut file) => {
            file.write_all(b"*\n")?;
            true
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && gitignore.is_file() => {
            false
        }
        Err(error) => return Err(error.into()),
    };

    Ok(RuntimeIgnoreResult {
        directory_created,
        gitignore_created,
    })
}

/// Subdirectories created under `clickhouse/`; `config.d` is the project's server config layer.
#[cfg(unix)]
pub const CLICKHOUSE_SCAFFOLD: [&str; 6] = [
    "tables",
    "materialized_views",
    "queries",
    "seed",
    "udfs",
    "config.d",
];

/// Initialize [`init_dir`]; inside an existing project this creates a nested one.
#[cfg(unix)]
pub fn init() -> Result<InitResult> {
    let dir = init_dir()?;
    let runtime_ignore = ensure_runtime_gitignore_in(&dir.join(PROJECT_STATE_DIR))?;

    let clickhouse_scaffold_created =
        create_project_scaffold(dir.join("clickhouse"), &CLICKHOUSE_SCAFFOLD)?;
    let postgres_scaffold_created = create_project_scaffold(
        dir.join("postgres"),
        &["tables", "views", "functions", "queries", "seed"],
    )?;

    Ok(InitResult {
        clickhouse_dir_created: runtime_ignore.directory_created,
        runtime_gitignore_created: runtime_ignore.gitignore_created,
        clickhouse_scaffold_created,
        postgres_scaffold_created,
    })
}

#[cfg(unix)]
fn create_project_scaffold(dir: PathBuf, subdirs: &[&str]) -> Result<bool> {
    let mut created = false;
    for subdir in subdirs {
        let path = dir.join(subdir);
        if !path.exists() {
            std::fs::create_dir_all(&path)?;
            std::fs::write(path.join(".gitkeep"), "")?;
            created = true;
        }
    }

    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A canonical temporary tree, so paths compare equal to discovered ones.
    struct Tree(tempfile::TempDir);

    impl Tree {
        fn new() -> Self {
            Self(tempfile::tempdir().unwrap())
        }

        fn path(&self, relative: &str) -> PathBuf {
            let root = self.0.path().canonicalize().unwrap();
            if relative.is_empty() {
                root
            } else {
                root.join(relative)
            }
        }

        fn dir(&self, relative: &str) -> PathBuf {
            let path = self.path(relative);
            std::fs::create_dir_all(&path).unwrap();
            path
        }

        fn mark(&self, relative: &str) -> PathBuf {
            let dir = self.dir(relative);
            std::fs::create_dir(dir.join(PROJECT_STATE_DIR)).unwrap();
            dir
        }

        /// A ceiling at the tree's root, so no test sees the real filesystem
        /// above it.
        fn ceiling(&self) -> PathBuf {
            self.path("")
        }
    }

    fn all_owned(_: &Path, _: &Metadata) -> bool {
        true
    }

    fn marked(dir: PathBuf) -> ProjectRoot {
        ProjectRoot {
            dir,
            kind: ProjectRootKind::Marked,
        }
    }

    fn unmarked(dir: PathBuf) -> ProjectRoot {
        ProjectRoot {
            dir,
            kind: ProjectRootKind::Unmarked,
        }
    }

    #[test]
    fn the_current_directory_marker_wins_over_an_ancestor() {
        let tree = Tree::new();
        tree.mark("app");
        let cwd = tree.mark("app/sub");
        assert_eq!(
            discover_project_root(&cwd, Some(&tree.ceiling()), all_owned),
            marked(cwd.clone())
        );
    }

    #[test]
    fn the_nearest_ancestor_project_wins() {
        let tree = Tree::new();
        tree.mark("app");
        let nested = tree.mark("app/nested");
        let cwd = tree.dir("app/nested/src/deep");
        assert_eq!(
            discover_project_root(&cwd, Some(&tree.ceiling()), all_owned),
            marked(nested)
        );
    }

    #[test]
    fn nothing_found_leaves_the_current_directory_unmarked() {
        let tree = Tree::new();
        let cwd = tree.dir("app/sub");
        assert_eq!(
            discover_project_root(&cwd, Some(&tree.ceiling()), all_owned),
            unmarked(cwd)
        );
    }

    #[test]
    fn the_home_directory_marker_is_global_not_a_project_for_subdirectories() {
        let tree = Tree::new();
        let home = tree.mark("home");
        let cwd = tree.dir("home/work/app");
        assert_eq!(
            discover_project_root(&cwd, Some(&home), all_owned),
            unmarked(cwd)
        );
    }

    #[test]
    fn nothing_above_the_home_directory_is_considered() {
        let tree = Tree::new();
        tree.mark("");
        let home = tree.dir("home");
        let cwd = tree.dir("home/work");
        assert_eq!(
            discover_project_root(&cwd, Some(&home), all_owned),
            unmarked(cwd)
        );
        assert_eq!(
            discover_project_root(&home, Some(&home), all_owned),
            unmarked(home.clone())
        );
    }

    #[test]
    fn the_home_directory_itself_can_be_the_current_project() {
        let tree = Tree::new();
        let home = tree.mark("home");
        assert_eq!(
            discover_project_root(&home, Some(&home), all_owned),
            marked(home.clone())
        );
    }

    #[test]
    fn a_project_below_home_is_found_from_its_subdirectories() {
        let tree = Tree::new();
        let home = tree.mark("home");
        let project = tree.mark("home/app");
        let cwd = tree.dir("home/app/src");
        assert_eq!(
            discover_project_root(&cwd, Some(&home), all_owned),
            marked(project)
        );
    }

    #[test]
    fn outside_home_the_walk_continues_past_it() {
        let tree = Tree::new();
        let project = tree.mark("srv/app");
        let home = tree.mark("home");
        let cwd = tree.dir("srv/app/sub");
        assert_eq!(
            discover_project_root(&cwd, Some(&home), all_owned),
            marked(project)
        );
    }

    #[test]
    fn an_ancestor_marker_owned_by_someone_else_is_skipped() {
        let tree = Tree::new();
        let owned_project = tree.mark("shared");
        let foreign = tree.mark("shared/foreign");
        let cwd = tree.dir("shared/foreign/sub");
        let foreign_marker = foreign.join(PROJECT_STATE_DIR);
        let owned = |marker: &Path, _: &Metadata| marker != foreign_marker;
        assert_eq!(
            discover_project_root(&cwd, Some(&tree.ceiling()), owned),
            marked(owned_project)
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_ancestor_marker_is_ignored() {
        let tree = Tree::new();
        let target = tree.dir("elsewhere/.clickhouse");
        let app = tree.dir("app");
        std::os::unix::fs::symlink(&target, app.join(PROJECT_STATE_DIR)).unwrap();
        let cwd = tree.dir("app/sub");
        assert_eq!(
            discover_project_root(&cwd, Some(&tree.ceiling()), all_owned),
            unmarked(cwd)
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_ownership_trusts_own_directories_and_not_system_ones() {
        let tree = Tree::new();
        let marker = tree.mark("app").join(PROJECT_STATE_DIR);
        let metadata = std::fs::symlink_metadata(&marker).unwrap();
        assert!(owned_by_current_user(&marker, &metadata));

        // Owned by TrustedInstaller, never by the test account.
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let metadata = std::fs::symlink_metadata(&system).unwrap();
        assert!(!owned_by_current_user(&system, &metadata));
    }

    fn overridden(dir: PathBuf) -> ProjectRoot {
        ProjectRoot {
            dir,
            kind: ProjectRootKind::Override,
        }
    }

    fn refusal(error: std::io::Error) -> ProjectDirOverrideReason {
        error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<ProjectDirOverrideError>())
            .expect("an override refusal")
            .reason
    }

    #[test]
    fn the_override_replaces_discovery_with_or_without_a_marker() {
        let tree = Tree::new();
        let home = tree.dir("home");
        tree.mark("app");
        let cwd = tree.dir("app/sub");
        let unmarked_target = tree.dir("elsewhere");
        let marked_target = tree.mark("other");
        for target in [unmarked_target, marked_target] {
            assert_eq!(
                resolve_project_root(Some(target.as_os_str()), &cwd, Some(&home), all_owned)
                    .unwrap(),
                overridden(target)
            );
        }
    }

    #[test]
    fn a_relative_override_resolves_against_the_current_directory() {
        let tree = Tree::new();
        let target = tree.dir("app");
        let cwd = tree.dir("app/sub/deep");
        assert_eq!(
            override_project_root(Some("../..".as_ref()), &cwd, None).unwrap(),
            Some(overridden(target))
        );
    }

    #[test]
    fn an_unset_or_empty_override_falls_back_to_discovery() {
        let tree = Tree::new();
        let project = tree.mark("app");
        let cwd = tree.dir("app/sub");
        for value in [None, Some("".as_ref())] {
            assert_eq!(
                resolve_project_root(value, &cwd, Some(&tree.ceiling()), all_owned).unwrap(),
                marked(project.clone())
            );
        }
    }

    #[test]
    fn a_missing_file_or_home_override_is_refused() {
        let tree = Tree::new();
        let home = tree.mark("home");
        let cwd = tree.dir("work");
        std::fs::write(tree.path("file"), "").unwrap();
        for (value, reason) in [
            (tree.path("missing"), ProjectDirOverrideReason::Missing),
            (tree.path("file"), ProjectDirOverrideReason::NotADirectory),
            (home.clone(), ProjectDirOverrideReason::HomeDirectory),
            (
                tree.path("work/../home/."),
                ProjectDirOverrideReason::HomeDirectory,
            ),
        ] {
            let error = override_project_root(Some(value.as_os_str()), &cwd, Some(&home))
                .expect_err("refused");
            assert_eq!(refusal(error), reason, "{}", value.display());
        }
    }

    #[cfg(unix)]
    #[test]
    fn scaffold_creates_subdirs_with_gitkeep() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("postgres");
        let subdirs = ["tables", "materialized_views", "queries", "seed"];

        let created = create_project_scaffold(dir.clone(), &subdirs).unwrap();
        assert!(created);

        for subdir in &subdirs {
            let path = dir.join(subdir);
            assert!(path.is_dir(), "{} should be a directory", path.display());
            assert!(
                path.join(".gitkeep").is_file(),
                "{}/.gitkeep should exist",
                path.display()
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn scaffold_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("clickhouse");
        let subdirs = ["tables", "queries"];

        assert!(create_project_scaffold(dir.clone(), &subdirs).unwrap());
        assert!(!create_project_scaffold(dir.clone(), &subdirs).unwrap());

        assert!(dir.join("tables").join(".gitkeep").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn scaffold_repair_of_any_one_subdir_is_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("postgres");
        let subdirs = ["tables", "views", "functions"];
        assert!(create_project_scaffold(dir.clone(), &subdirs).unwrap());

        std::fs::remove_dir_all(dir.join("views")).unwrap();
        assert!(create_project_scaffold(dir.clone(), &subdirs).unwrap());
        assert!(dir.join("views").join(".gitkeep").is_file());
    }
}
