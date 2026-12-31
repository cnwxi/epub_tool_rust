//! Best-effort cleanup for app-owned caches.
//!
//! Android stages inputs and per-batch outputs in the application cache.
//! Published books live in user-selected directories. Desktop keeps transient
//! workspace spool directories in the system temporary directory. Cleanup is
//! deliberately limited to those app-owned locations: exported files, source
//! EPUBs and desktop output files are never touched.

use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

#[cfg(any(target_os = "android", test))]
use std::{collections::BTreeSet, path::PathBuf};

#[cfg(target_os = "android")]
const STAGING_DIRECTORY: &str = "epub-tool-inputs";
#[cfg(target_os = "android")]
const WORKSPACE_DIRECTORY: &str = "workspace-temp";
const WORKSPACE_PREFIX: &str = ".epub-tool-workspace-";

#[cfg(target_os = "android")]
const STALE_WORKSPACE_AGE: Duration = Duration::ZERO;
#[cfg(not(target_os = "android"))]
const STALE_WORKSPACE_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// Removes Android import/result cache entries that are not in `retained_paths`
/// and stale workspace spool directories. Paths outside the app-owned cache
/// roots are ignored.
pub(crate) fn prune(app: &tauri::AppHandle, retained_paths: &[String]) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;

        let retained = retained_path_set(retained_paths);
        let cache_root = app
            .path()
            .app_cache_dir()
            .map_err(|error| format!("无法定位应用缓存目录: {error}"))?;
        remove_unretained(&cache_root.join(STAGING_DIRECTORY), &retained);
        prune_workspaces(&cache_root.join(WORKSPACE_DIRECTORY), STALE_WORKSPACE_AGE);
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, retained_paths);
        prune_workspaces(&std::env::temp_dir(), STALE_WORKSPACE_AGE);
    }

    Ok(())
}

#[cfg(target_os = "android")]
fn retained_path_set(paths: &[String]) -> BTreeSet<PathBuf> {
    paths
        .iter()
        .flat_map(|path| {
            let path = PathBuf::from(path);
            let canonical = fs::canonicalize(&path).ok();
            std::iter::once(path).chain(canonical)
        })
        .collect()
}

#[cfg(any(target_os = "android", test))]
fn is_retained(path: &Path, retained: &BTreeSet<PathBuf>) -> bool {
    retained.contains(path)
        || fs::canonicalize(path).is_ok_and(|canonical| retained.contains(&canonical))
}

/// Deletes every file below `root` that is not retained, then removes import
/// directories that became empty. The root itself is kept.
#[cfg(any(target_os = "android", test))]
fn remove_unretained(root: &Path, retained: &BTreeSet<PathBuf>) -> usize {
    let Ok(entries) = fs::read_dir(root) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            removed += remove_unretained(&path, retained);
            if fs::read_dir(&path).is_ok_and(|mut entries| entries.next().is_none()) {
                let _ = fs::remove_dir(&path);
            }
        } else if !is_retained(&path, retained) && fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Removes stale workspace spool directories left by another process.
fn prune_workspaces(root: &Path, min_age: Duration) -> usize {
    let Ok(entries) = fs::read_dir(root) else {
        return 0;
    };
    let current_pid = std::process::id();
    let mut removed = 0;
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.strip_prefix(WORKSPACE_PREFIX))
            .and_then(|suffix| suffix.split('-').next())
            .and_then(|pid| pid.parse::<u32>().ok())
        else {
            continue;
        };
        if pid == current_pid {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        if modified.elapsed().unwrap_or_default() < min_age {
            continue;
        }
        if fs::remove_dir_all(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::{prune_workspaces, remove_unretained};
    use std::{
        collections::BTreeSet,
        fs,
        path::PathBuf,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "epub-tool-cache-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn keeps_queued_inputs_and_removes_old_results_and_unused_imports() {
        let root = scratch("staging");
        let kept = root.join("import-a/book.epub");
        let old_result = root.join("import-a/book_reformat_epub.epub");
        let dropped = root.join("import-b/book.epub");
        let cover = root.join("import-b/cover.png");
        for path in [&kept, &old_result, &dropped, &cover] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"data").unwrap();
        }

        let retained = BTreeSet::from([kept.clone()]);
        assert_eq!(remove_unretained(&root, &retained), 3);

        assert!(kept.is_file());
        assert!(!old_result.exists());
        assert!(!dropped.exists());
        assert!(!cover.exists());
        assert!(kept.parent().unwrap().is_dir());
        assert!(!dropped.parent().unwrap().exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn removes_only_stale_workspace_directories() {
        let root = scratch("workspace");
        let current = root.join(format!(".epub-tool-workspace-{}-1", std::process::id()));
        let stale = root.join(format!(".epub-tool-workspace-{}-1", u32::MAX));
        let unrelated = root.join("other-tool-data");
        for path in [&current, &stale, &unrelated] {
            fs::create_dir_all(path).unwrap();
            fs::write(path.join("members.bin"), b"data").unwrap();
        }

        assert_eq!(prune_workspaces(&root, Duration::ZERO), 1);

        assert!(current.is_dir());
        assert!(!stale.exists());
        assert!(unrelated.is_dir());
        fs::remove_dir_all(root).unwrap();
    }
}
