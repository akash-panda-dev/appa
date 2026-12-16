use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::meeting::{MeetingStatus, notes, text_sha256};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Window {
    Read,
    Publish,
}

type Hook = Box<dyn FnMut(&Path, Window)>;
thread_local! {
    static WINDOW: RefCell<Option<Hook>> = const { RefCell::new(None) };
}

pub(super) fn publication_window(directory: &Path, window: Window) {
    WINDOW.with_borrow_mut(|hook| {
        if let Some(hook) = hook {
            hook(directory, window);
        }
    });
}

fn fixture(name: &str) -> (PathBuf, PathBuf) {
    let id = format!("write-{name}-{}", std::process::id());
    let base = std::env::temp_dir().join(format!("appa-{id}"));
    let directory = base.join(&id);
    fs::create_dir_all(&directory).unwrap();
    let export = base.join("2026-10-15 1418 Meeting.md");
    let markdown = "# Old title\n\n## Transcript\n\nA transcript.\n";
    fs::write(&export, markdown).unwrap();
    let manifest: MeetingManifest = serde_json::from_value(serde_json::json!({
        "schema_version": 1, "id": id, "title": "Old title", "status": "complete",
        "created_at_ms": 1_760_000_000_000_u64, "duration_ms": 60_000,
        "system": {"file": "system.wav", "samples": 0, "dropped_packets": 0},
        "microphone": {"file": "microphone.wav", "samples": 0, "dropped_packets": 0},
        "export_path": export, "export_sha256": text_sha256(markdown.as_bytes())
    }))
    .unwrap();
    write_manifest(&directory, &manifest).unwrap();
    (base, directory)
}

#[test]
fn rename_claims_before_read_and_releases_after_read_failure() {
    let (base, directory) = fixture("claim-before-read");
    let id = directory.file_name().unwrap().to_str().unwrap();
    let claim = InProgress::claim(id).unwrap();
    fs::write(directory.join("manifest.json"), "invalid").unwrap();
    assert!(
        rename(&directory, "User title", true)
            .unwrap_err()
            .to_string()
            .contains("busy")
    );
    drop(claim);
    assert!(rename(&directory, "User title", true).is_err());
    assert!(InProgress::claim(id).is_some());
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn active_recording_rename_still_saves_the_user_title() {
    let (base, directory) = fixture("active");
    let mut manifest = read_manifest(&directory).unwrap();
    manifest.status = MeetingStatus::Recording;
    manifest.export_path = None;
    write_manifest(&directory, &manifest).unwrap();
    let renamed = rename(&directory, "User title", false).unwrap();
    assert_eq!(renamed.status, MeetingStatus::Recording);
    assert_eq!(read_manifest(&directory).unwrap().title, "User title");
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn merge_preserves_an_editor_save_during_temporary_write_and_its_ownership() {
    let (base, directory) = fixture("external-merge");
    let mut manifest = read_manifest(&directory).unwrap();
    let path = manifest.export_path.clone().unwrap();
    let hash = manifest.export_sha256.clone();
    let external = path.clone();
    markdown::BEFORE_RECHECK.set(Some(Box::new(move || {
        fs::write(external, "# My external transcript\n").unwrap();
    })));
    assert!(
        notes::retitle_markdown_file(
            &path,
            &mut manifest.export_sha256,
            "Old title",
            "User title",
        )
        .is_err()
    );
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        "# My external transcript\n"
    );
    assert_eq!(manifest.export_sha256, hash);
    assert_no_temporaries(&base);
    fs::remove_dir_all(base).unwrap();
}

fn assert_no_temporaries(base: &Path) {
    assert!(!fs::read_dir(base).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".tmp")
    }));
}

#[test]
fn a_save_during_render_preserves_the_external_bytes_and_hash() {
    let (base, directory) = fixture("external-render");
    let manifest = read_manifest(&directory).unwrap();
    let path = manifest.export_path.unwrap();
    let mut written = manifest.export_sha256.clone();
    let result = markdown::rewrite(
        &path,
        &mut written,
        markdown::RewritePolicy::WholeFileIfOwned,
        |_| {
            fs::write(&path, "Saved during rendering.\n").unwrap();
            "Replacement.\n".into()
        },
    );
    assert!(result.is_err());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "Saved during rendering.\n"
    );
    assert_eq!(written, manifest.export_sha256);
    assert_no_temporaries(&base);
    fs::remove_dir_all(base).unwrap();
}
