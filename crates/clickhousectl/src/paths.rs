use crate::error::{Error, Result};
use std::path::{Path, PathBuf};

/// Returns the current user's home directory (`HOME` on Unix, `USERPROFILE` on Windows).
///
/// The single home lookup: an empty value counts as unknown, so global state
/// never lands in a relative `.clickhouse` under the working directory.
pub fn home_dir() -> Result<PathBuf> {
    known_home(std::env::home_dir()).ok_or_else(|| {
        Error::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Could not determine home directory",
        ))
    })
}

fn known_home(home: Option<PathBuf>) -> Option<PathBuf> {
    home.filter(|home| !home.as_os_str().is_empty())
}

pub fn base_dir() -> Result<PathBuf> {
    Ok(home_dir()?.join(".clickhouse"))
}

#[cfg(unix)]
pub fn versions_dir() -> Result<PathBuf> {
    Ok(base_dir()?.join("versions"))
}

/// Ensures `version` is a single visible directory name so joining it onto
/// `versions_dir()` cannot traverse directories or collide with `.`-prefixed staging dirs.
#[cfg(unix)]
pub fn validate_installed_version(version: &str) -> Result<()> {
    let reason = if version.is_empty() {
        Some("is empty")
    } else if version.starts_with('.') {
        Some("starts with '.'")
    } else if version.contains(['/', '\\', '\0']) || Path::new(version).is_absolute() {
        Some("contains a path separator")
    } else {
        None
    };
    match reason {
        Some(reason) => Err(Error::InvalidVersion(format!(
            "'{version}' {reason}; pass an exact version from `clickhousectl local list`"
        ))),
        None => Ok(()),
    }
}

#[cfg(unix)]
pub fn version_dir(version: &str) -> Result<PathBuf> {
    Ok(versions_dir()?.join(version))
}

#[cfg(unix)]
pub fn binary_path(version: &str) -> Result<PathBuf> {
    Ok(version_dir(version)?.join("clickhouse"))
}

#[cfg(unix)]
pub fn default_file() -> Result<PathBuf> {
    Ok(base_dir()?.join("default"))
}

#[cfg(unix)]
pub fn configs_dir() -> Result<PathBuf> {
    Ok(base_dir()?.join("configs"))
}

#[cfg(unix)]
pub fn global_config_d_dir() -> Result<PathBuf> {
    Ok(base_dir()?.join(GLOBAL_CONFIG_D))
}

#[cfg(unix)]
const BASE_LAYOUT: [&str; 3] = ["versions", "configs", GLOBAL_CONFIG_D];

#[cfg(unix)]
const GLOBAL_CONFIG_D: &str = "config.d";

#[cfg(unix)]
pub fn ensure_dirs() -> Result<()> {
    ensure_base_layout_in(&base_dir()?)
}

#[cfg(unix)]
fn ensure_base_layout_in(base: &Path) -> Result<()> {
    for dir in BASE_LAYOUT {
        ensure_dir(&base.join(dir))?;
    }
    Ok(())
}

#[cfg(unix)]
pub(crate) fn ensure_dir(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path).map_err(|source| Error::CreateDir {
        path: path.to_path_buf(),
        source,
    })
}

/// Atomically replace `path` via a same-directory tempfile with `mode` set
/// (Unix mode bits; owner-only NTFS DACL on Windows when `mode` is owner-only)
/// before writing and `sync_all()` before rename. Parent must exist.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8], mode: u32) -> std::io::Result<()> {
    atomic_write_with(path, bytes, mode, sync_directory)
}

fn atomic_write_with(
    path: &Path,
    bytes: &[u8],
    #[cfg_attr(not(any(unix, windows)), allow(unused_variables))] mode: u32,
    sync_parent: impl FnOnce(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    use std::io::Write;

    let dir = path.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{} has no parent directory", path.display()),
        )
    })?;
    let prefix = format!(
        ".{}.",
        path.file_name()
            .map(|name| name.to_string_lossy())
            .unwrap_or_default()
    );
    let mut temporary = tempfile::Builder::new().prefix(&prefix).tempfile_in(dir)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        temporary
            .as_file()
            .set_permissions(std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(windows)]
    if mode & 0o077 == 0 {
        restrict_windows_dacl_to_owner(temporary.path())?;
    }

    temporary.write_all(bytes)?;
    temporary.as_file().sync_all()?;
    // Close the write handle before renaming so Windows AV minifilters and
    // network shares do not reject `MoveFileExW` with ERROR_SHARING_VIOLATION.
    let temp_path = temporary.into_temp_path();
    persist_temp_path(temp_path, path)?;

    // The rename is already authoritative; returning a directory fsync error
    // could make callers roll back work already persisted (e.g. delete a live API key).
    let _ = sync_parent(dir);

    Ok(())
}

#[cfg(not(windows))]
fn persist_temp_path(temp_path: tempfile::TempPath, path: &Path) -> std::io::Result<()> {
    temp_path.persist(path).map_err(|error| {
        std::io::Error::new(
            error.error.kind(),
            format!("failed to replace {}: {}", path.display(), error.error),
        )
    })
}

#[cfg(windows)]
fn persist_temp_path(mut temp_path: tempfile::TempPath, path: &Path) -> std::io::Result<()> {
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION};

    let mut attempts = 0;
    loop {
        match temp_path.persist(path) {
            Ok(()) => return Ok(()),
            Err(error)
                if attempts < 10
                    && matches!(
                        error.error.raw_os_error(),
                        Some(code)
                            if code == ERROR_SHARING_VIOLATION as i32
                                || code == ERROR_ACCESS_DENIED as i32
                    ) =>
            {
                attempts += 1;
                temp_path = error.path;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(error) => {
                return Err(std::io::Error::new(
                    error.error.kind(),
                    format!("failed to replace {}: {}", path.display(), error.error),
                ));
            }
        }
    }
}

/// Apply a protected NTFS DACL granting full access only to the current user's
/// SID, `SYSTEM`, and built-in `Administrators` (preventing inherited `Users`
/// read access when project-local secrets live outside `%USERPROFILE%`).
/// Filesystems without ACL support (e.g. FAT32/exFAT) are left untouched.
#[cfg(windows)]
fn restrict_windows_dacl_to_owner(path: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_INVALID_FUNCTION, ERROR_NOT_SUPPORTED, ERROR_SUCCESS, HANDLE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
    };
    use windows_sys::Win32::Security::{
        ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetTokenInformation,
        PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, TOKEN_QUERY, TOKEN_USER,
        TokenUser,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token: HANDLE = null_mut();
    // SAFETY: `GetCurrentProcess` returns a pseudo-handle; `token` is a valid out-pointer.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mut buffer = [0u64; 16];
    let mut length = 0u32;
    // SAFETY: `token` is open with TOKEN_QUERY and `buffer` is 8-byte aligned
    // and large enough for TOKEN_USER + SECURITY_MAX_SID_SIZE (84 bytes).
    let queried = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            std::mem::size_of_val(&buffer) as u32,
            &mut length,
        )
    } != 0;
    // SAFETY: `token` was opened above and is closed exactly once.
    unsafe { CloseHandle(token) };
    if !queried {
        return Err(std::io::Error::last_os_error());
    }

    let mut sid_ptr: *mut u16 = null_mut();
    // SAFETY: `buffer` holds a valid TOKEN_USER whose User.Sid points into `buffer`.
    if unsafe {
        ConvertSidToStringSidW(
            (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid,
            &mut sid_ptr,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `ConvertSidToStringSidW` allocates a NUL-terminated UTF-16 string
    // owned by the caller until `LocalFree`.
    let sid_len = unsafe {
        let mut len = 0;
        while *sid_ptr.add(len) != 0 {
            len += 1;
        }
        len
    };
    let user_sid =
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(sid_ptr, sid_len) });
    // SAFETY: `sid_ptr` was allocated by `ConvertSidToStringSidW` and is freed once.
    unsafe { LocalFree(sid_ptr.cast()) };

    let sddl: Vec<u16> = format!("D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FA;;;{user_sid})")
        .encode_utf16()
        .chain([0])
        .collect();
    let mut sd: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `sddl` is NUL-terminated UTF-16 and `sd` is a valid out-pointer.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            null_mut(),
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }

    let mut dacl_present = 0;
    let mut dacl: *mut ACL = null_mut();
    let mut dacl_defaulted = 0;
    // SAFETY: `sd` is a valid security descriptor allocated above; `dacl` borrows from `sd`.
    let got_dacl =
        unsafe { GetSecurityDescriptorDacl(sd, &mut dacl_present, &mut dacl, &mut dacl_defaulted) }
            != 0;
    let result = if !got_dacl || dacl_present == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        // Use SetNamedSecurityInfoW rather than SetSecurityInfo on the temp
        // File handle because tempfile opens the handle without WRITE_DAC.
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `wide` is NUL-terminated and outlives the call; `dacl` points
        // inside `sd`, which stays alive until `LocalFree` below.
        let status = unsafe {
            SetNamedSecurityInfoW(
                wide.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                dacl,
                null_mut(),
            )
        };
        if status == ERROR_SUCCESS
            || status == ERROR_INVALID_FUNCTION
            || status == ERROR_NOT_SUPPORTED
        {
            Ok(())
        } else {
            Err(std::io::Error::from_raw_os_error(status as i32))
        }
    };
    // SAFETY: `sd` was allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
    unsafe { LocalFree(sd) };
    result
}

#[cfg(unix)]
fn sync_directory(dir: &Path) -> std::io::Result<()> {
    std::fs::File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
fn sync_directory(_dir: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(unix)]
pub fn global_bin_dir() -> Result<PathBuf> {
    Ok(home_dir()?.join(".local").join("bin"))
}

#[cfg(unix)]
pub fn global_clickhouse_symlink() -> Result<PathBuf> {
    Ok(global_bin_dir()?.join("clickhouse"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_or_absent_home_is_unknown() {
        assert_eq!(known_home(None), None);
        assert_eq!(known_home(Some(PathBuf::new())), None);
        let home = std::env::temp_dir();
        assert_eq!(known_home(Some(home.clone())), Some(home));
    }

    #[cfg(unix)]
    #[test]
    fn validate_installed_version_accepts_only_a_single_visible_component() {
        for version in ["25.12.9.61", "25.8.1.1-lts", "head"] {
            validate_installed_version(version).unwrap();
        }
        for version in [
            "",
            ".",
            "..",
            ".staging-25.12",
            "../x",
            "a/b",
            "a\\b",
            "/abs",
            "a\0b",
        ] {
            let error = validate_installed_version(version).unwrap_err();
            assert!(matches!(error, Error::InvalidVersion(_)), "{version:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn base_layout_creates_every_global_directory_and_is_idempotent() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join(".clickhouse");
        ensure_base_layout_in(&base).unwrap();
        ensure_base_layout_in(&base).unwrap();
        for dir in BASE_LAYOUT {
            assert!(base.join(dir).is_dir(), "{dir}");
        }
        let home_base = base_dir().unwrap();
        for accessor in [versions_dir(), configs_dir(), global_config_d_dir()] {
            let dir = accessor.unwrap();
            let relative = dir.strip_prefix(&home_base).unwrap().to_str().unwrap();
            assert!(BASE_LAYOUT.contains(&relative), "{relative}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn ensure_dir_includes_path_and_not_a_directory_cause() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("not-a-directory");
        std::fs::write(&file, "content").unwrap();
        let directory = file.join("versions");

        let error = ensure_dir(&directory).unwrap_err();
        let Error::CreateDir { path, source } = &error else {
            panic!("expected create-directory error: {error}");
        };

        assert_eq!(path, &directory);
        assert_eq!(source.kind(), std::io::ErrorKind::NotADirectory);
        let message = error.to_string();
        assert!(
            message.contains(&format!("'{}'", directory.display())),
            "{message}"
        );
        assert!(message.ends_with(&source.to_string()), "{message}");
    }

    #[test]
    fn atomic_write_succeeds_when_directory_sync_fails() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("file.json");
        atomic_write_with(&path, b"new", 0o600, |_| {
            Err(std::io::Error::other("directory sync failed"))
        })
        .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
    }
}
