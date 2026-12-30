#![cfg(target_os = "linux")]
use agentbase_backend::directories::*;
use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use tempfile::tempdir;

fn fixture() -> tempfile::TempDir {
    let root = tempdir().unwrap();
    let dir = root.path().join(".skillhub");
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(dir, Permissions::from_mode(0o700)).unwrap();
    for name in ["a", "b", "c"] {
        fs::create_dir(root.path().join(name)).unwrap();
    }
    root
}

fn replace(paths: &[&str]) -> Change {
    Change::Replace {
        roots: paths.iter().map(|s| s.to_string()).collect(),
    }
}

fn file(home: &Path) -> PathBuf {
    home.join(".skillhub/agentbase-directories.json")
}

fn write(home: &Path, change: &Change) -> State {
    let rev = list(home).unwrap().revision;
    let p = preview(home, &rev, change).unwrap();
    apply(home, &rev, change, &p.review, true).unwrap()
}

#[test]
fn explicit_grants_have_one_recovery_list_and_separate_stream_identities() {
    let root = fixture();
    let home = root.path();
    let a = home.join("a");
    let b = home.join("b");
    fs::write(
        home.join("skillhub.config.json"),
        r#"{"projectDirs":["/"]}"#,
    )
    .unwrap();
    let initial = list(home).unwrap();
    assert!(initial.roots.is_empty() && !initial.can_restore && !file(home).exists());
    let change = replace(&["~/a/"]);
    let p = preview(home, &initial.revision, &change).unwrap();
    assert_eq!(p.added, std::slice::from_ref(&a));
    assert!(p.removed.is_empty());
    assert!(matches!(
        apply(home, &initial.revision, &change, &p.review, false),
        Err(Error::Confirmation)
    ));
    assert!(matches!(
        apply(home, &initial.revision, &replace(&["~/b"]), &p.review, true),
        Err(Error::Conflict)
    ));
    assert!(!file(home).exists());
    let first = apply(home, &initial.revision, &change, &p.review, true).unwrap();
    assert!(first.can_restore);
    assert_eq!(
        fs::metadata(file(home)).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let old = grant(home, &a).unwrap();
    let added = write(home, &replace(&["~/a", "~/b"]));
    assert_eq!(grant(home, &a), Some(old.clone()));
    assert_eq!(added.roots, vec![a.clone(), b.clone()]);
    let revoked = write(home, &replace(&["~/b"]));
    assert_eq!(grant(home, &a), None);
    let restore = preview(home, &revoked.revision, &Change::Restore).unwrap();
    assert_eq!(restore.added, std::slice::from_ref(&a));
    assert_eq!(grant(home, &a), None);
    assert_eq!(write(home, &Change::Restore).roots, added.roots);
    let restored = grant(home, &a).unwrap();
    assert_ne!(restored, old);
    assert!(!write(home, &Change::Forget).can_restore);
    assert_eq!(grant(home, &a), Some(restored));
    assert!(matches!(
        preview(home, &first.revision, &change),
        Err(Error::Conflict)
    ));
    assert!(matches!(
        preview(home, &list(home).unwrap().revision, &Change::Restore),
        Err(Error::Unchanged)
    ));
}

#[test]
fn reviewed_identity_must_survive_first_save_and_later_directory_replacement() {
    let root = fixture();
    let home = root.path();
    let a = home.join("a");
    let change = replace(&["~/a"]);
    let rev = list(home).unwrap().revision;
    let p = preview(home, &rev, &change).unwrap();
    fs::rename(&a, home.join("away")).unwrap();
    fs::create_dir(&a).unwrap();
    assert!(matches!(
        apply(home, &rev, &change, &p.review, true),
        Err(Error::Conflict)
    ));
    assert!(!file(home).exists());
    write(home, &change);
    fs::rename(&a, home.join("moved")).unwrap();
    fs::create_dir(&a).unwrap();
    assert_eq!(grant(home, &a), None);
    assert_eq!(list(home).unwrap().unavailable, std::slice::from_ref(&a));
    write(home, &replace(&["~/a", "~/b"]));
    assert_eq!(grant(home, &a), None);
    write(home, &replace(&["~/b"]));
    assert!(list(home).unwrap().unavailable.is_empty());
    write(home, &change);
    assert!(grant(home, &a).is_some());
}

#[test]
fn stale_and_concurrent_directory_updates_never_replace_a_later_list() {
    let root = fixture();
    let home = root.path();
    let initial = write(home, &replace(&["~/a"]));
    let change = replace(&["~/b"]);
    let p = preview(home, &initial.revision, &change).unwrap();
    let dir = fs::File::open(home.join(".skillhub")).unwrap();
    dir.lock().unwrap();
    assert!(matches!(
        apply(home, &initial.revision, &change, &p.review, true),
        Err(Error::Conflict)
    ));
    dir.unlock().unwrap();
    let second = write(home, &replace(&["~/c"]));
    assert!(matches!(
        apply(home, &initial.revision, &change, &p.review, true),
        Err(Error::Conflict)
    ));
    assert_eq!(list(home).unwrap().revision, second.revision);
    let text = fs::read(file(home)).unwrap();
    fs::rename(file(home), home.join("other")).unwrap();
    fs::write(file(home), text).unwrap();
    fs::set_permissions(file(home), Permissions::from_mode(0o600)).unwrap();
    assert!(matches!(
        preview(home, &second.revision, &change),
        Err(Error::Conflict)
    ));
}

#[test]
fn reject_ambiguous_paths_malformed_documents_shared_files_and_symlinks() {
    let root = fixture();
    let home = root.path();
    symlink(home.join("a"), home.join("link")).unwrap();
    let rev = list(home).unwrap().revision;
    for change in [
        replace(&["a"]),
        replace(&["~//a"]),
        replace(&["/"]),
        replace(&["~/a/../b"]),
        replace(&["~/missing"]),
        replace(&["~/a", "~/a/"]),
        replace(&["~/link"]),
        replace(&["~/a\n"]),
    ] {
        assert!(matches!(preview(home, &rev, &change), Err(Error::Path)));
    }
    let target = home.join("user-file");
    fs::write(&target, "[]").unwrap();
    fs::set_permissions(&target, Permissions::from_mode(0o600)).unwrap();
    symlink(&target, file(home)).unwrap();
    assert!(matches!(list(home), Err(Error::Invalid)));
    fs::remove_file(file(home)).unwrap();
    fs::hard_link(&target, file(home)).unwrap();
    assert!(matches!(list(home), Err(Error::Invalid)));
    fs::remove_file(file(home)).unwrap();
    fs::write(
        file(home),
        r#"{"version":1,"grants":[],"unrecognized":true}"#,
    )
    .unwrap();
    fs::set_permissions(file(home), Permissions::from_mode(0o600)).unwrap();
    assert!(matches!(list(home), Err(Error::Invalid)));
    assert_eq!(fs::read_to_string(target).unwrap(), "[]");
}
