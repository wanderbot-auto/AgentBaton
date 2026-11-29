//! Read-only discovery on the desktop host. Registration and probing retain
//! the existing exact executable digest and native confirmation checks.

use serde_json::{json, Value};
use std::collections::HashSet;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

const MAX_PATH_ENTRIES: usize = 128;
const MAX_NODE_INSTALLATIONS: usize = 8;
const MAX_CANDIDATES_PER_AGENT: usize = 4;

const HOST_BIN_DIRS: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"];
const USER_BIN_DIRS: &[&str] = &[
    ".local/bin",
    ".npm-global/bin",
    ".bun/bin",
    ".volta/bin",
    ".local/share/pnpm",
    "Library/pnpm",
    ".qoder/bin",
    "bin",
];

pub(crate) fn discover() -> Vec<Value> {
    let path = env::var_os("PATH");
    let home = env::var_os("HOME").map(PathBuf::from);
    discover_in(&search_directories(path.as_deref(), home.as_deref()))
}

fn search_directories(path: Option<&OsStr>, home: Option<&Path>) -> Vec<PathBuf> {
    let mut directories = Vec::new();
    if let Some(path) = path {
        directories.extend(env::split_paths(path).take(MAX_PATH_ENTRIES));
    }
    directories.extend(HOST_BIN_DIRS.iter().map(PathBuf::from));

    if let Some(home) = home.filter(|home| home.is_absolute()) {
        directories.extend(USER_BIN_DIRS.iter().map(|dir| home.join(dir)));
        let root = home.join(".nvm/versions/node");
        if let Ok(entries) = fs::read_dir(root) {
            let mut versions: Vec<_> = entries
                .take(MAX_PATH_ENTRIES)
                .filter_map(Result::ok)
                .filter_map(|entry| {
                    let name = entry.file_name();
                    let mut parts = name.to_str()?.strip_prefix('v')?.split('.');
                    let major = parts.next()?.parse::<u64>().ok()?;
                    let minor = parts.next()?.parse::<u64>().ok()?;
                    let patch = parts.next()?.parse::<u64>().ok()?;
                    if parts.next().is_some() {
                        return None;
                    }
                    Some(((major, minor, patch), entry.path().join("bin")))
                })
                .collect();
            versions.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            directories.extend(
                versions
                    .into_iter()
                    .take(MAX_NODE_INSTALLATIONS)
                    .map(|(_, path)| path),
            );
        }
    }

    let mut seen = HashSet::new();
    directories.retain(|directory| directory.is_absolute() && seen.insert(directory.clone()));
    directories
}

fn candidate_paths<'a>(
    directories: &'a [PathBuf],
    executables: &'a [&'a str],
    limit: usize,
) -> impl Iterator<Item = String> + 'a {
    let mut seen = HashSet::new();
    directories
        .iter()
        .flat_map(move |directory| executables.iter().map(move |name| directory.join(name)))
        .filter_map(move |candidate| {
            let path = fs::canonicalize(candidate).ok()?;
            let text = path.to_str()?;
            if text.len() > 4096 || text.chars().any(char::is_control) {
                return None;
            }
            let metadata = fs::metadata(&path).ok()?;
            if !metadata.is_file()
                || metadata.permissions().mode() & 0o111 == 0
                || !seen.insert((metadata.dev(), metadata.ino()))
            {
                return None;
            }
            Some(text.to_owned())
        })
        .take(limit)
}

fn discover_in(directories: &[PathBuf]) -> Vec<Value> {
    let supported: &[(&str, &[&str])] = &[
        ("codex", &["codex"]),
        ("claude_code", &["claude-agent-acp"]),
        ("qoder", &["qoder", "qodercli"]),
    ];
    let mut candidates = Vec::new();
    for &(provider, executables) in supported {
        let count = candidates.len();
        candidates.extend(
            candidate_paths(directories, executables, MAX_CANDIDATES_PER_AGENT)
                .map(|path| json!({"provider":provider,"executable":path,"status":"detected"})),
        );
        if provider == "claude_code" && candidates.len() == count {
            candidates.extend(candidate_paths(directories, &["claude"], 1).map(
                |path| json!({"provider":provider,"executable":path,"status":"adapter_required"}),
            ));
        }
    }
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let root = loop {
                let root = env::temp_dir().join(format!(
                    "agentbaton-discovery-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&root) {
                    Ok(()) => break root.canonicalize().unwrap(),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("Unable to create discovery fixture: {error}"),
                }
            };
            Self(root)
        }

        fn executable(&self, name: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(
                &path,
                format!("#!/bin/sh\ntouch '{}'\n", self.0.join("ran").display()),
            )
            .unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            path
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn finds_supported_routes_without_running_any_detected_program() {
        let fixture = Fixture::new();
        let codex = fixture.executable("home/bin/codex");
        let adapter = fixture.executable("home/bin/claude-agent-acp");
        let qoder = fixture.executable("path/qoder");
        symlink(&qoder, fixture.0.join("path/qodercli")).unwrap();
        fixture.executable("path/claude");
        let path = fixture.0.join("path");
        symlink(&codex, path.join("codex")).unwrap();
        let search = search_directories(Some(path.as_os_str()), Some(&fixture.0.join("home")));
        let results = discover_in(&[search[0].clone(), fixture.0.join("home/bin")]);
        assert_eq!(
            results,
            vec![
                json!({"provider":"codex","executable":codex,"status":"detected"}),
                json!({"provider":"claude_code","executable":adapter,"status":"detected"}),
                json!({"provider":"qoder","executable":qoder,"status":"detected"}),
            ]
        );
        assert!(!fixture.0.join("ran").exists());
    }

    #[test]
    fn reports_claude_cli_as_missing_adapter_and_skips_non_executables() {
        let fixture = Fixture::new();
        let claude = fixture.executable("bin/claude");
        let codex = fixture.executable("bin/codex");
        fs::set_permissions(codex, fs::Permissions::from_mode(0o600)).unwrap();
        fs::create_dir(fixture.0.join("bin/qodercli")).unwrap();
        assert_eq!(
            discover_in(&[fixture.0.join("bin")]),
            vec![json!({"provider":"claude_code","executable":claude,"status":"adapter_required"})]
        );
    }

    #[test]
    fn skips_relative_path_and_finds_user_installations_without_shell_startup() {
        let fixture = Fixture::new();
        let home = fixture.0.join("home");
        let node_old = fixture.executable("home/.nvm/versions/node/v9.1.9/bin/codex");
        let node_new = fixture.executable("home/.nvm/versions/node/v22.1.0/bin/codex");
        fixture.executable("home/.local/bin/qodercli");
        let path = env::join_paths([Path::new(""), Path::new("relative")]).unwrap();
        let directories = search_directories(Some(&path), Some(&home));
        assert!(directories.iter().all(|dir| dir.is_absolute()));
        assert!(directories.contains(&home.join(".local/bin")));
        let nvm_dirs: Vec<_> = directories
            .into_iter()
            .filter(|dir| dir.starts_with(home.join(".nvm")))
            .collect();
        let found: Vec<_> = candidate_paths(&nvm_dirs, &["codex"], 10).collect();
        assert_eq!(
            found,
            vec![node_new.to_str().unwrap(), node_old.to_str().unwrap()]
        );
    }
}
