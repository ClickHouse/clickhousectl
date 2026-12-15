//! Target-neutral UDF layout, `Value`-level definition validation, and
//! deterministic source walking shared by `local udf` and `cloud udf`.
//!
//! Returns [`UdfInputError`] rather than target-specific error types so each
//! surface maps into its own error model.

use serde_json::Value;
use std::fmt;
use std::path::{Path, PathBuf};

/// Matches the `udfs/` entry of the `local init` scaffold.
pub const DEFAULT_UDF_PARENT: &str = "clickhouse/udfs";
pub const DEFINITION_FILE: &str = "udf.json";
pub const PYTHON_ENTRYPOINT: &str = "main.py";
pub const NATIVE_ENTRYPOINT: &str = "main";
/// Architecture directories deployed for `native` UDFs (matching Cloud upload layout).
pub const NATIVE_ARCH_DIRS: [&str; 2] = ["amd64", "arm64"];
pub const EXCLUDED_DIRS: &[&str] = &["__pycache__"];

/// `--dir PATH`: the parent directory that contains `<NAME>/`. Flattened into
/// every command that takes a UDF name, so the flag reads identically
/// everywhere. Omitted, it is [`DEFAULT_UDF_PARENT`] under the project root,
/// so it works from any subdirectory; a given path stays relative to the
/// current directory. clap cannot render that default, so the help names it.
#[derive(clap::Args, Debug, Clone)]
pub struct UdfDirArg {
    /// Parent directory containing NAME/ [default: <project root>/clickhouse/udfs]
    #[arg(long = "dir", value_name = "PATH")]
    pub dir: Option<PathBuf>,
}

impl UdfDirArg {
    #[cfg(unix)]
    pub fn is_default(&self) -> bool {
        self.dir.is_none()
    }

    pub fn parent(&self) -> std::io::Result<PathBuf> {
        match &self.dir {
            Some(dir) => Ok(dir.clone()),
            None => default_udf_parent(),
        }
    }
}

pub fn default_udf_parent() -> std::io::Result<PathBuf> {
    Ok(crate::init::project_root()?.dir.join(DEFAULT_UDF_PARENT))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UdfRuntimeKind {
    Python311,
    Native,
}

#[cfg(unix)]
impl UdfRuntimeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Python311 => "python3.11",
            Self::Native => "native",
        }
    }
}

#[derive(Debug)]
pub enum UdfInputError {
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
    Invalid {
        path: PathBuf,
        reason: String,
    },
    /// Path does not exist; kept separate so callers can suggest scaffolding.
    Missing {
        path: PathBuf,
    },
}

impl fmt::Display for UdfInputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, source } => write!(f, "cannot read {}: {source}", path.display()),
            Self::Parse { path, source } => {
                write!(f, "{} is not valid JSON: {source}", path.display())
            }
            Self::Invalid { path, reason } => write!(f, "{} {reason}", path.display()),
            Self::Missing { path } => write!(f, "{} {SOURCE_DIR_MISSING}", path.display()),
        }
    }
}

impl std::error::Error for UdfInputError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read { source, .. } => Some(source),
            Self::Parse { source, .. } => Some(source),
            Self::Invalid { .. } | Self::Missing { .. } => None,
        }
    }
}

fn invalid(path: &Path, reason: impl Into<String>) -> UdfInputError {
    UdfInputError::Invalid {
        path: path.to_path_buf(),
        reason: reason.into(),
    }
}

/// Matches the Cloud API identifier pattern `^[A-Za-z][A-Za-z0-9_]*$`.
pub fn validate_function_name(value: &str) -> Result<(), String> {
    let mut bytes = value.bytes();
    if !bytes.next().is_some_and(|b| b.is_ascii_alphabetic())
        || !bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err("Use a letter followed by letters, digits or underscores".into());
    }
    Ok(())
}

pub const SOURCE_DIR_MISSING: &str = "does not exist";

/// Resolve `<parent>/<name>/`, rejecting symlinks without following them.
pub fn resolve_source_dir(parent: &Path, name: &str) -> Result<PathBuf, UdfInputError> {
    let dir = parent.join(name);
    match std::fs::symlink_metadata(&dir) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Err(invalid(&dir, "is a symbolic link"))
        }
        Ok(metadata) if metadata.is_dir() => Ok(dir),
        Ok(_) => Err(invalid(&dir, "is not a directory")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(UdfInputError::Missing { path: dir })
        }
        Err(source) => Err(UdfInputError::Read { path: dir, source }),
    }
}

pub fn load_definition(path: &Path) -> Result<Value, UdfInputError> {
    let contents = std::fs::read_to_string(path).map_err(|source| UdfInputError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_str(&contents).map_err(|source| UdfInputError::Parse {
        path: path.to_path_buf(),
        source,
    })
}

pub fn load_definition_from_dir(dir: &Path) -> Result<Value, UdfInputError> {
    if !dir.is_dir() {
        return Err(invalid(dir, "is not a directory"));
    }
    load_definition(&dir.join(DEFINITION_FILE))
}

/// Reject a `udf.json` whose `functionName` disagrees with `name`; missing
/// names are left to [`validate_definition`].
pub fn check_function_name(value: &Value, name: &str) -> Result<(), String> {
    match value.get("functionName").and_then(Value::as_str) {
        Some(found) if found != name => Err(format!(
            "functionName is {found}, but the command targets {name}"
        )),
        _ => Ok(()),
    }
}

/// Pre-deserialization shape checks returning `type`: rejects CLI-owned
/// `uploadId`, out-of-range integers, explicit nulls on non-nullable fields,
/// invalid identifiers, and (when `require_name`) missing `functionName`.
/// Unknown keys and enum variants are checked by target-specific deserialization.
pub fn validate_definition(value: &Value, require_name: bool) -> Result<String, String> {
    let object = value
        .as_object()
        .ok_or_else(|| "UDF definition must be a JSON object".to_string())?;
    if object.contains_key("uploadId") {
        return Err("Omit uploadId; the CLI creates a fresh upload session".into());
    }
    for name in [
        "commandReadTimeout",
        "commandWriteTimeout",
        "maxCommandExecutionTime",
        "poolSize",
        "memoryLimitMib",
    ] {
        if let Some(value) = object.get(name).filter(|v| !v.is_null()) {
            let max = if name == "memoryLimitMib" {
                1_048_576
            } else {
                i64::MAX
            };
            if !value.as_i64().is_some_and(|v| (1..=max).contains(&v)) {
                return Err(format!("UDF {name} must be an integer from 1 to {max}"));
            }
        }
    }
    let kind = object
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| "UDF definition requires type".to_string())?
        .to_owned();
    // Option<T> is also used for non-nullable optional request fields; reject
    // explicit null here instead of silently converting it into omission.
    for name in [
        "runtime",
        "type",
        "deterministic",
        "sendChunkHeader",
        "format",
        "sandboxType",
        "sandboxVersion",
        "commandReadTimeout",
        "commandWriteTimeout",
    ] {
        if object.get(name).is_some_and(Value::is_null) {
            return Err(format!("UDF {name} cannot be null"));
        }
    }
    if kind == "executable_pool" {
        for name in ["poolSize", "maxCommandExecutionTime"] {
            if object.get(name).is_some_and(Value::is_null) {
                return Err(format!("UDF {name} cannot be null for executable_pool"));
            }
        }
    }
    for name in ["returnName", "functionName"] {
        if let Some(value) = object.get(name).filter(|v| !v.is_null()) {
            let valid = value
                .as_str()
                .is_some_and(|v| validate_function_name(v).is_ok());
            if !valid {
                return Err(format!("Invalid UDF {name}"));
            }
        }
    }
    if require_name && !object.get("functionName").is_some_and(Value::is_string) {
        return Err("UDF definition requires functionName".into());
    }
    if let Some(arguments) = object.get("arguments").and_then(Value::as_array) {
        for argument in arguments {
            if argument
                .get("name")
                .and_then(Value::as_str)
                .is_none_or(|v| validate_function_name(v).is_err())
            {
                return Err("Every UDF argument requires a valid name".into());
            }
        }
    }
    Ok(kind)
}

/// Remove `functionName` for version-create requests, which carry it in the URL.
pub fn strip_function_name(value: &mut Value) -> Option<String> {
    value
        .as_object_mut()?
        .remove("functionName")
        .and_then(|name| name.as_str().map(str::to_owned))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEntry {
    pub relative: PathBuf,
    pub absolute: PathBuf,
    pub is_dir: bool,
    /// Unix permission bits (`mode & 0o7777`).
    pub mode: u32,
}

/// Walk a UDF directory deterministically (depth-first, sorted by name),
/// skipping dotfiles and [`EXCLUDED_DIRS`], and rejecting symlinks (Cloud
/// rejects archives containing them). `python3.11` walks everything except root
/// `udf.json` and requires `main.py`; `native` walks only `amd64/` and `arm64/`
/// (ignoring root build files) and requires `main` in each.
pub fn collect_source_entries(
    dir: &Path,
    runtime: UdfRuntimeKind,
) -> Result<Vec<SourceEntry>, UdfInputError> {
    collect_source_entries_for(dir, runtime, &NATIVE_ARCH_DIRS)
}

/// Like [`collect_source_entries`], restricting `native` UDFs to
/// `native_arches` (local needs only the host arch; Cloud needs both).
pub fn collect_source_entries_for(
    dir: &Path,
    runtime: UdfRuntimeKind,
    native_arches: &[&str],
) -> Result<Vec<SourceEntry>, UdfInputError> {
    if !dir.is_dir() {
        return Err(invalid(dir, "is not a directory"));
    }
    let mut entries = Vec::new();
    match runtime {
        UdfRuntimeKind::Python311 => {
            walk(dir, dir, Path::new(""), true, &mut entries)?;
            if !entries.iter().any(|entry| !entry.is_dir) {
                return Err(invalid(dir, "contains no files to deploy"));
            }
            if !has_file(&entries, Path::new(PYTHON_ENTRYPOINT)) {
                return Err(invalid(
                    dir,
                    format!(
                        "is missing {PYTHON_ENTRYPOINT}, the entrypoint required by runtime python3.11"
                    ),
                ));
            }
        }
        UdfRuntimeKind::Native => {
            for arch in NATIVE_ARCH_DIRS
                .into_iter()
                .filter(|arch| native_arches.contains(arch))
            {
                let arch_dir = dir.join(arch);
                let metadata = match std::fs::symlink_metadata(&arch_dir) {
                    Ok(metadata) => metadata,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(source) => {
                        return Err(UdfInputError::Read {
                            path: arch_dir,
                            source,
                        });
                    }
                };
                if metadata.file_type().is_symlink() {
                    return Err(invalid(dir, format!("contains a symbolic link at {arch}")));
                }
                if !metadata.is_dir() {
                    continue;
                }
                let relative = PathBuf::from(arch);
                let mode = entry_mode(&metadata, &relative, true);
                entries.push(SourceEntry {
                    relative,
                    absolute: arch_dir.clone(),
                    is_dir: true,
                    mode,
                });
                walk(dir, &arch_dir, Path::new(arch), false, &mut entries)?;
            }
            let missing: Vec<String> = NATIVE_ARCH_DIRS
                .into_iter()
                .filter(|arch| native_arches.contains(arch))
                .map(|arch| format!("{arch}/{NATIVE_ENTRYPOINT}"))
                .filter(|binary| !has_file(&entries, Path::new(binary)))
                .collect();
            if !missing.is_empty() {
                let reason = if native_arches.len() == NATIVE_ARCH_DIRS.len() {
                    format!(
                        "is missing {}/{NATIVE_ENTRYPOINT} or {}/{NATIVE_ENTRYPOINT}, the binaries runtime native requires",
                        NATIVE_ARCH_DIRS[0], NATIVE_ARCH_DIRS[1]
                    )
                } else {
                    format!(
                        "is missing {}, the binary runtime native runs on this host",
                        missing.join(" and ")
                    )
                };
                return Err(invalid(dir, reason));
            }
        }
    }
    Ok(entries)
}

fn has_file(entries: &[SourceEntry], relative: &Path) -> bool {
    entries
        .iter()
        .any(|entry| !entry.is_dir && entry.relative == relative)
}

/// Default Unix permission bits for a UDF entry on platforms without POSIX
/// mode bits (Windows): directories and every regular file under a native
/// architecture directory (`amd64/`, `arm64/`, at any depth) get `0o755`, all
/// other files get `0o644`. There is no exec bit to read, and a native
/// architecture directory holds binaries: a missing exec bit fails at runtime
/// in Cloud, while an extra one is harmless.
#[cfg(any(not(unix), test))]
fn default_unix_mode(relative: &Path, is_dir: bool) -> u32 {
    if is_dir || is_under_native_arch_dir(relative) {
        0o755
    } else {
        0o644
    }
}

#[cfg(any(not(unix), test))]
fn is_under_native_arch_dir(relative: &Path) -> bool {
    let mut components = relative.components();
    let (Some(std::path::Component::Normal(arch)), Some(_)) =
        (components.next(), components.next())
    else {
        return false;
    };
    arch.to_str()
        .is_some_and(|arch| NATIVE_ARCH_DIRS.contains(&arch))
}

#[cfg(unix)]
fn entry_mode(metadata: &std::fs::Metadata, _relative: &Path, _is_dir: bool) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o7777
}

#[cfg(not(unix))]
fn entry_mode(_metadata: &std::fs::Metadata, relative: &Path, is_dir: bool) -> u32 {
    default_unix_mode(relative, is_dir)
}

fn walk(
    root: &Path,
    current: &Path,
    prefix: &Path,
    at_root: bool,
    out: &mut Vec<SourceEntry>,
) -> Result<(), UdfInputError> {
    let read = |source| UdfInputError::Read {
        path: current.to_path_buf(),
        source,
    };
    let mut children = std::fs::read_dir(current)
        .map_err(read)?
        .collect::<std::io::Result<Vec<_>>>()
        .map_err(read)?;
    children.sort_by_key(|child| child.file_name());
    for child in children {
        let name = child.file_name();
        let name_text = name.to_string_lossy();
        if name_text.starts_with('.') || (at_root && name_text == DEFINITION_FILE) {
            continue;
        }
        let absolute = child.path();
        let relative = prefix.join(&name);
        let metadata =
            std::fs::symlink_metadata(&absolute).map_err(|source| UdfInputError::Read {
                path: absolute.clone(),
                source,
            })?;
        let file_type = metadata.file_type();
        if file_type.is_symlink() {
            return Err(invalid(
                root,
                format!("contains a symbolic link at {}", relative.display()),
            ));
        }
        let mode = entry_mode(&metadata, &relative, file_type.is_dir());
        if file_type.is_dir() {
            if EXCLUDED_DIRS.contains(&name_text.as_ref()) {
                continue;
            }
            out.push(SourceEntry {
                relative: relative.clone(),
                absolute: absolute.clone(),
                is_dir: true,
                mode,
            });
            walk(root, &absolute, &relative, false, out)?;
        } else if file_type.is_file() {
            out.push(SourceEntry {
                relative,
                absolute,
                is_dir: false,
                mode,
            });
        } else {
            return Err(invalid(
                root,
                format!(
                    "contains an unsupported file type at {}",
                    relative.display()
                ),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn definition(kind: &str, with_name: bool) -> Value {
        let mut value = json!({
            "type": kind,
            "runtime": "native",
            "arguments": [{"name": "x", "type": "UInt64"}],
            "returnType": "UInt64"
        });
        if with_name {
            value["functionName"] = json!("my_udf");
        }
        value
    }

    fn write(path: &Path, contents: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }

    fn listed(entries: &[SourceEntry]) -> Vec<(String, bool)> {
        entries
            .iter()
            .map(|entry| {
                let normalized = entry
                    .relative
                    .components()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                (normalized, entry.is_dir)
            })
            .collect()
    }

    fn invalid_reason(error: UdfInputError, path: &Path) -> String {
        match error {
            UdfInputError::Invalid {
                path: found,
                reason,
            } if found == path => reason,
            other => panic!("expected Invalid for {}, got {other:?}", path.display()),
        }
    }

    #[test]
    fn function_names_follow_the_api_pattern() {
        for ok in ["a", "A", "abc_1", "my_udf", "Z9"] {
            assert!(validate_function_name(ok).is_ok(), "{ok}");
        }
        for bad in ["", "1abc", "_x", "a-b", "a b", "../oops", "ünï"] {
            assert!(validate_function_name(bad).is_err(), "{bad}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn resolve_source_dir_accepts_only_a_real_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let parent = tmp.path().join("udfs");
        std::fs::create_dir_all(parent.join("real")).unwrap();
        write(&parent.join("file"), "");
        std::os::unix::fs::symlink(parent.join("real"), parent.join("linked")).unwrap();

        assert_eq!(
            resolve_source_dir(&parent, "real").unwrap(),
            parent.join("real")
        );
        assert!(matches!(
            resolve_source_dir(&parent, "missing").unwrap_err(),
            UdfInputError::Missing { path } if path == parent.join("missing")
        ));
        let file = invalid_reason(
            resolve_source_dir(&parent, "file").unwrap_err(),
            &parent.join("file"),
        );
        let linked = invalid_reason(
            resolve_source_dir(&parent, "linked").unwrap_err(),
            &parent.join("linked"),
        );
        assert_ne!(file, linked);
    }

    #[test]
    fn check_function_name_compares_against_the_command_name() {
        assert!(check_function_name(&definition("executable", true), "my_udf").is_ok());
        assert!(check_function_name(&definition("executable", false), "other").is_ok());
        let error = check_function_name(&definition("executable", true), "other").unwrap_err();
        assert!(
            error.contains("my_udf") && error.contains("other"),
            "{error}"
        );
    }

    #[test]
    fn load_definition_reports_missing_dir_file_and_bad_json_distinctly() {
        let tmp = tempfile::tempdir().unwrap();
        let missing_dir = tmp.path().join("missing");
        assert!(matches!(
            load_definition_from_dir(&missing_dir).unwrap_err(),
            UdfInputError::Invalid { path, reason } if path == missing_dir && reason == "is not a directory"
        ));

        let dir = tmp.path().join("udf");
        std::fs::create_dir(&dir).unwrap();
        let error = load_definition_from_dir(&dir).unwrap_err();
        assert!(
            matches!(&error, UdfInputError::Read { path, .. } if path == &dir.join("udf.json"))
        );
        let file = dir.join("udf.json").display().to_string();
        assert!(error.to_string().contains(&file), "{error}");

        write(&dir.join("udf.json"), "{ not json");
        let error = load_definition_from_dir(&dir).unwrap_err();
        let UdfInputError::Parse { path, source } = &error else {
            panic!("expected Parse, got {error:?}");
        };
        assert_eq!(path, &dir.join("udf.json"));
        assert!(error.to_string().contains(&file), "{error}");
        assert!(error.to_string().contains(&source.to_string()), "{error}");

        write(&dir.join("udf.json"), r#"{"functionName": "f"}"#);
        assert_eq!(
            load_definition_from_dir(&dir).unwrap(),
            json!({"functionName": "f"})
        );
    }

    #[test]
    fn validate_definition_returns_the_kind_for_valid_input() {
        assert_eq!(
            validate_definition(&definition("executable", true), true).unwrap(),
            "executable"
        );
        assert_eq!(
            validate_definition(&definition("executable_pool", false), false).unwrap(),
            "executable_pool"
        );
        let mut nullable = definition("executable", true);
        nullable["memoryLimitMib"] = Value::Null;
        nullable["returnName"] = Value::Null;
        assert!(validate_definition(&nullable, true).is_ok());
        let mut future = definition("future", true);
        future["typo"] = json!(1);
        assert_eq!(validate_definition(&future, true).unwrap(), "future");
    }

    #[test]
    fn validate_definition_rejects_shape_errors_naming_the_field() {
        let max = i64::MAX.to_string();
        let cases: Vec<(&str, Value, Vec<&str>)> = vec![
            ("deterministic", Value::Null, vec!["deterministic"]),
            (
                "memoryLimitMib",
                json!(0),
                vec!["memoryLimitMib", "1048576"],
            ),
            (
                "memoryLimitMib",
                json!(1_048_577),
                vec!["memoryLimitMib", "1048576"],
            ),
            (
                "commandReadTimeout",
                json!(-1),
                vec!["commandReadTimeout", max.as_str()],
            ),
            ("poolSize", json!("2"), vec!["poolSize", max.as_str()]),
            ("uploadId", json!("old"), vec!["uploadId"]),
            ("functionName", json!("../oops"), vec!["functionName"]),
            ("returnName", json!("1x"), vec!["returnName"]),
            ("arguments", json!([{"type": "String"}]), vec!["name"]),
            ("type", json!(1), vec!["type"]),
        ];
        for (key, value, identifiers) in cases {
            let mut input = definition("executable", true);
            input[key] = value;
            let error = validate_definition(&input, true).unwrap_err();
            for identifier in identifiers {
                assert!(error.contains(identifier), "{key}: {error}");
            }
        }

        let mut pool = definition("executable_pool", true);
        pool["poolSize"] = Value::Null;
        let error = validate_definition(&pool, true).unwrap_err();
        assert!(
            error.contains("poolSize") && error.contains("executable_pool"),
            "{error}"
        );

        let error = validate_definition(&definition("executable", false), true).unwrap_err();
        assert!(error.contains("functionName"), "{error}");
        assert!(validate_definition(&json!([]), false).is_err());
    }

    #[test]
    fn strip_function_name_removes_and_returns_the_name() {
        let mut value = definition("executable", true);
        assert_eq!(strip_function_name(&mut value).as_deref(), Some("my_udf"));
        assert!(value.get("functionName").is_none());
        assert_eq!(strip_function_name(&mut value), None);
        assert_eq!(strip_function_name(&mut json!(1)), None);
    }

    #[cfg(unix)]
    #[test]
    fn python_entries_are_sorted_and_skip_definition_hidden_and_cache_entries() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        write(&dir.join("udf.json"), "{}");
        write(&dir.join("main.py"), "print(1)\n");
        write(&dir.join(".env"), "SECRET=1\n");
        write(&dir.join("lib/helper.py"), "x = 1\n");
        write(&dir.join("lib/__pycache__/helper.pyc"), "");
        write(&dir.join("data/.hidden"), "");
        write(&dir.join("bin/tool"), "#!/bin/sh\n");
        std::fs::set_permissions(dir.join("bin/tool"), std::fs::Permissions::from_mode(0o755))
            .unwrap();

        let entries = collect_source_entries(dir, UdfRuntimeKind::Python311).unwrap();
        assert_eq!(
            listed(&entries),
            vec![
                ("bin".to_string(), true),
                ("bin/tool".to_string(), false),
                ("data".to_string(), true),
                ("lib".to_string(), true),
                ("lib/helper.py".to_string(), false),
                ("main.py".to_string(), false),
            ]
        );
        let tool = entries
            .iter()
            .find(|entry| entry.relative == Path::new("bin/tool"))
            .unwrap();
        assert_eq!(tool.mode & 0o111, 0o111);
        assert_eq!(tool.absolute, dir.join("bin/tool"));
    }

    #[cfg(unix)]
    #[test]
    fn python_entries_reject_symlinks_empty_dirs_and_a_missing_entrypoint() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("udf");
        std::fs::create_dir(&dir).unwrap();

        let empty = invalid_reason(
            collect_source_entries(&dir, UdfRuntimeKind::Python311).unwrap_err(),
            &dir,
        );

        write(&dir.join("lib/helper.py"), "");
        let no_entrypoint = invalid_reason(
            collect_source_entries(&dir, UdfRuntimeKind::Python311).unwrap_err(),
            &dir,
        );
        assert!(no_entrypoint.contains(PYTHON_ENTRYPOINT), "{no_entrypoint}");
        assert_ne!(empty, no_entrypoint);

        write(&dir.join("main.py"), "");
        std::os::unix::fs::symlink(dir.join("lib/helper.py"), dir.join("link.py")).unwrap();
        let reason = invalid_reason(
            collect_source_entries(&dir, UdfRuntimeKind::Python311).unwrap_err(),
            &dir,
        );
        assert!(reason.ends_with(" link.py"), "{reason}");

        let missing = tmp.path().join("missing");
        let reason = invalid_reason(
            collect_source_entries(&missing, UdfRuntimeKind::Native).unwrap_err(),
            &missing,
        );
        assert!(!reason.contains(NATIVE_ENTRYPOINT), "{reason}");
    }

    #[cfg(unix)]
    #[test]
    fn native_entries_are_only_the_architecture_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("udf");
        write(&dir.join("udf.json"), "{}");
        write(&dir.join("Cargo.toml"), "[package]\n");
        write(&dir.join("src/main.rs"), "fn main() {}\n");
        write(&dir.join("amd64/main"), "binary\n");
        write(&dir.join("amd64/model.bin"), "weights\n");
        write(&dir.join("amd64/.cache"), "");
        write(&dir.join("arm64/main"), "binary\n");
        write(&dir.join("arm64/__pycache__/x.pyc"), "");
        // Symlinks outside architecture dirs are not inspected.
        std::os::unix::fs::symlink(dir.join("Cargo.toml"), dir.join("link")).unwrap();

        let entries = collect_source_entries(&dir, UdfRuntimeKind::Native).unwrap();
        assert_eq!(
            listed(&entries),
            vec![
                ("amd64".to_string(), true),
                ("amd64/main".to_string(), false),
                ("amd64/model.bin".to_string(), false),
                ("arm64".to_string(), true),
                ("arm64/main".to_string(), false),
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn native_entries_require_both_binaries_and_reject_links_inside() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("udf");
        write(&dir.join("udf.json"), "{}");
        write(&dir.join("amd64/main"), "binary\n");
        let reason = invalid_reason(
            collect_source_entries(&dir, UdfRuntimeKind::Native).unwrap_err(),
            &dir,
        );
        assert!(
            reason.contains("amd64/main") && reason.contains("arm64/main"),
            "{reason}"
        );

        std::fs::create_dir_all(dir.join("arm64")).unwrap();
        assert!(collect_source_entries(&dir, UdfRuntimeKind::Native).is_err());
        write(&dir.join("arm64/main"), "binary\n");
        assert!(collect_source_entries(&dir, UdfRuntimeKind::Native).is_ok());

        std::os::unix::fs::symlink(dir.join("amd64/main"), dir.join("arm64/extra")).unwrap();
        let reason = invalid_reason(
            collect_source_entries(&dir, UdfRuntimeKind::Native).unwrap_err(),
            &dir,
        );
        assert!(reason.ends_with(" arm64/extra"), "{reason}");
        std::fs::remove_file(dir.join("arm64/extra")).unwrap();

        std::fs::remove_dir_all(dir.join("arm64")).unwrap();
        std::os::unix::fs::symlink(dir.join("amd64"), dir.join("arm64")).unwrap();
        let reason = invalid_reason(
            collect_source_entries(&dir, UdfRuntimeKind::Native).unwrap_err(),
            &dir,
        );
        assert!(reason.ends_with(" arm64"), "{reason}");
    }

    #[test]
    fn native_entries_for_one_architecture_need_and_yield_only_that_binary() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("native_fn");
        write(&dir.join("arm64/main"), "binary\n");

        let reason = invalid_reason(
            collect_source_entries_for(&dir, UdfRuntimeKind::Native, &["amd64"]).unwrap_err(),
            &dir,
        );
        assert!(reason.contains("amd64/main"), "{reason}");
        assert!(!reason.contains("arm64"), "{reason}");

        write(&dir.join("amd64/main"), "binary\n");
        let entries = collect_source_entries_for(&dir, UdfRuntimeKind::Native, &["amd64"]).unwrap();
        assert_eq!(
            listed(&entries),
            vec![
                ("amd64".to_string(), true),
                ("amd64/main".to_string(), false)
            ]
        );
        std::fs::remove_file(dir.join("amd64/main")).unwrap();
        assert!(collect_source_entries_for(&dir, UdfRuntimeKind::Native, &["arm64"]).is_ok());
    }

    #[test]
    fn default_unix_mode_marks_directories_and_native_arch_files_executable() {
        assert_eq!(default_unix_mode(Path::new("amd64"), true), 0o755);
        assert_eq!(default_unix_mode(Path::new("lib"), true), 0o755);
        for executable in [
            PathBuf::from("amd64").join("main"),
            PathBuf::from("arm64").join("main"),
            PathBuf::from("amd64").join("model.bin"),
            PathBuf::from("arm64").join("nested").join("helper"),
        ] {
            assert_eq!(
                default_unix_mode(&executable, false),
                0o755,
                "{executable:?}"
            );
        }
        for plain in [
            PathBuf::from("main.py"),
            PathBuf::from("amd64"),
            PathBuf::from("lib").join("helper.py"),
            PathBuf::from("other").join("main"),
            PathBuf::from("lib").join("amd64").join("main"),
        ] {
            assert_eq!(default_unix_mode(&plain, false), 0o644, "{plain:?}");
        }
    }
}
