//! Project-root discovery and environment lookups for launcher-provided paths.
//!
//! The binary can run from anywhere, so the project root is located by
//! walking up from the current directory and looking for the client plus the
//! legacy data directory or a workspace `Cargo.toml`. The tray launcher sets
//! `FREELLMAPI_CONFIG_DIR` so generated configuration stays with its app data.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static PROJECT_ROOT: OnceLock<PathBuf> = OnceLock::new();

pub fn project_root() -> PathBuf {
    if let Some(p) = PROJECT_ROOT.get() {
        return p.clone();
    }
    if let Some(path) = std::env::var_os("FREELLMAPI_CONFIG_DIR") {
        let root = PathBuf::from(path);
        let _ = PROJECT_ROOT.set(root.clone());
        return root;
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let executable = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|dir| dir.to_path_buf()));
    let root = find_project_root(&cwd, executable.as_deref());
    let _ = PROJECT_ROOT.set(root.clone());
    root
}

fn ancestors(path: &Path) -> impl Iterator<Item = &Path> {
    path.ancestors()
}

fn is_release_root(dir: &Path) -> bool {
    // Release archives contain the dashboard beside the server binary but
    // intentionally omit the Rust workspace files.
    dir.join("client/dist/index.html").is_file()
}

fn is_project_root(dir: &Path) -> bool {
    (dir.join("client").is_dir() && dir.join("server/data").is_dir())
        || is_release_root(dir)
        || dir.join("Cargo.toml").exists()
            && std::fs::read_to_string(dir.join("Cargo.toml"))
                .map(|s| s.contains("[workspace]"))
                .unwrap_or(false)
}

fn find_project_root(cwd: &Path, executable_dir: Option<&Path>) -> PathBuf {
    if let Some(executable_dir) = executable_dir {
        if let Some(dir) = ancestors(executable_dir).find(|dir| is_release_root(dir)) {
            return dir.to_path_buf();
        }
    }

    let mut candidates: Vec<&Path> = ancestors(cwd).collect();
    if let Some(executable_dir) = executable_dir {
        for dir in ancestors(executable_dir) {
            if !candidates.contains(&dir) {
                candidates.push(dir);
            }
        }
    }
    candidates
        .iter()
        .copied()
        .find(|dir| is_project_root(dir))
        .unwrap_or(cwd)
        .to_path_buf()
}

/// Overrides the root — used by tests to work in temp directories.
pub fn set_project_root(path: PathBuf) {
    let _ = PROJECT_ROOT.set(path);
}

/// Reads a launcher or secret environment variable. Non-secret settings come
/// from `config.toml` instead.
pub fn env_string(key: &str) -> Option<String> {
    match std::env::var(key) {
        Ok(v) if !v.is_empty() => Some(v),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn executable_release_layout_is_a_project_root() {
        let unique = format!("freellmapi-env-test-{}", std::process::id());
        let root = std::env::temp_dir().join(unique);
        let dist = root.join("client/dist");
        let bin = root.join("bin");
        let outside = std::env::temp_dir();
        std::fs::create_dir_all(&dist).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(dist.join("index.html"), "").unwrap();

        assert_eq!(find_project_root(&outside, Some(&bin)), root);

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn executable_layout_wins_over_an_unrelated_workspace_cwd() {
        let unique = format!("freellmapi-env-test-cwd-{}", std::process::id());
        let base = std::env::temp_dir().join(unique);
        let release = base.join("release");
        let unrelated = base.join("unrelated");
        std::fs::create_dir_all(release.join("client/dist")).unwrap();
        std::fs::create_dir_all(&unrelated).unwrap();
        std::fs::write(release.join("client/dist/index.html"), "").unwrap();
        std::fs::write(unrelated.join("Cargo.toml"), "[workspace]\nmembers = []\n").unwrap();

        assert_eq!(find_project_root(&unrelated, Some(&release)), release);

        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn source_workspace_cwd_wins_over_an_external_cargo_target() {
        let unique = format!("freellmapi-env-test-target-{}", std::process::id());
        let base = std::env::temp_dir().join(unique);
        let source = base.join("source");
        let target_bin = base.join("cargo-target/target/debug");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::create_dir_all(&target_bin).unwrap();
        std::fs::write(source.join("Cargo.toml"), "[workspace]\nmembers = []\n").unwrap();
        std::fs::write(
            base.join("cargo-target/Cargo.toml"),
            "[workspace]\nmembers = []\n",
        )
        .unwrap();

        assert_eq!(find_project_root(&source, Some(&target_bin)), source);

        let _ = std::fs::remove_dir_all(base);
    }
}
