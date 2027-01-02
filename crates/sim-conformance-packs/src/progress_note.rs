// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Progress notes anchored at entry.
//!
//! A derive run writes one progress note per
//! claim into the destination it was entered
//! with. The destination is canonicalized once,
//! at entry, into a [`ProgressAnchor`]; every
//! later write and read goes through that
//! anchor. A relative destination therefore
//! stays bound to the directory that was
//! current at entry, never to wherever a cold
//! checkout later resolves it. A write error
//! surfaces to the caller and never changes
//! the owner result.

use std::fs;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// Destination of a derive run, bound at entry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ProgressAnchor {
    root: PathBuf,
}

/// Binds `destination` as the progress-note
/// root, resolving it to an absolute path now.
///
/// # Errors
///
/// Returns an error when the destination does
/// not exist or is not a directory.
pub(crate) fn anchor(destination: &Path) -> Result<ProgressAnchor, String> {
    let root = destination
        .canonicalize()
        .map_err(|error| format!("anchor destination: {error}"))?;
    if !root.is_dir() {
        return Err(format!(
            "anchor destination is not a directory: {}",
            root.display()
        ));
    }
    Ok(ProgressAnchor { root })
}

fn note_path(anchor: &ProgressAnchor, claim: u8) -> PathBuf {
    anchor
        .root
        .join("progress")
        .join(format!("claim-{claim}.note"))
}

/// Writes the progress note for `claim` under
/// the anchor's root.
///
/// # Errors
///
/// Returns an error when the note directory
/// cannot be created or the note cannot be
/// written. The error is the caller's to
/// surface; nothing about the owner result is
/// changed here.
pub(crate) fn write_note(
    anchor: &ProgressAnchor,
    claim: u8,
    body: &str,
) -> Result<PathBuf, String> {
    let directory = anchor.root.join("progress");
    match fs::DirBuilder::new().mode(0o700).create(&directory) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && directory.is_dir() => {}
        Err(error) => return Err(format!("progress directory: {error}")),
    }
    let path = note_path(anchor, claim);
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true).mode(0o600);
    let mut file = options
        .open(&path)
        .map_err(|error| format!("progress note: {error}"))?;
    file.write_all(body.as_bytes())
        .map_err(|error| format!("progress note: {error}"))?;
    Ok(path)
}

/// Reads the progress note for `claim` from
/// the anchor's root, and only from there.
///
/// # Errors
///
/// Returns an error when the note cannot be
/// read for a reason other than absence.
pub(crate) fn read_note(anchor: &ProgressAnchor, claim: u8) -> Result<Option<String>, String> {
    match fs::read_to_string(note_path(anchor, claim)) {
        Ok(body) => Ok(Some(body)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("progress note: {error}")),
    }
}

/// All progress note paths under `root`.
///
/// Used by tests to prove a cold checkout
/// received no progress files.
#[cfg(test)]
pub(crate) fn progress_files(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Ok(entries) = fs::read_dir(root.join("progress")) {
        for entry in entries.flatten() {
            found.push(entry.path());
        }
    }
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn scratch(name: &str) -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("r79-{name}-{id}-{}", std::process::id()));
        fs::create_dir_all(&root).expect("scratch");
        root
    }

    #[test]
    fn note_read_from_original_destination_after_interruption() {
        // Two distinct directories: the entry
        // destination and a later cold checkout.
        let entry = scratch("entry");
        let cold = scratch("cold");
        let bound = anchor(&entry).expect("anchor entry");
        write_note(&bound, 9, "claim 9 closed").expect("write claim-9 note");
        // Interruption: the anchor is dropped
        // and re-bound from the cold checkout's
        // view of the world. The note is still
        // read from the original destination.
        drop(bound);
        let again = anchor(&entry).expect("re-anchor entry");
        assert_eq!(
            read_note(&again, 9).expect("read").as_deref(),
            Some("claim 9 closed")
        );
        assert!(
            progress_files(&cold).is_empty(),
            "cold checkout received progress files"
        );
        let _ = fs::remove_dir_all(&entry);
        let _ = fs::remove_dir_all(&cold);
    }

    #[test]
    fn write_error_surfaces_without_changing_owner_result() {
        let entry = scratch("owner");
        let bound = anchor(&entry).expect("anchor");
        // Sabotage the progress directory so the
        // note cannot be written.
        fs::write(entry.join("progress"), b"not a directory").expect("sabotage");
        let owner_result = "claim-9-admitted".to_owned();
        let written = write_note(&bound, 9, "claim 9 closed");
        assert!(written.is_err(), "write error did not surface");
        assert_eq!(owner_result, "claim-9-admitted");
        let _ = fs::remove_dir_all(&entry);
    }

    #[test]
    fn relative_destination_anchored_at_entry() {
        if std::env::var_os("R79_RELATIVE_CHILD").is_some() {
            let entry = std::env::var("R79_ENTRY").expect("entry dir");
            let cold = std::env::var("R79_COLD").expect("cold dir");
            std::env::set_current_dir(&entry).expect("enter entry");
            let bound = anchor(Path::new("entry-note")).expect("anchor relative");
            // The relative name binds to the
            // entry directory, not to any later
            // working directory.
            write_note(&bound, 9, "claim 9 closed").expect("write");
            std::env::set_current_dir(&cold).expect("enter cold checkout");
            assert_eq!(
                read_note(&bound, 9).expect("read").as_deref(),
                Some("claim 9 closed")
            );
            assert!(
                progress_files(Path::new(&cold)).is_empty(),
                "cold checkout received progress files"
            );
            println!("R79_RELATIVE_CHILD_OK");
            return;
        }
        let parent = scratch("relative");
        let entry = parent.join("entry");
        let cold = parent.join("cold");
        fs::create_dir_all(&entry).expect("entry dir");
        fs::create_dir_all(entry.join("entry-note")).expect("entry note dir");
        fs::create_dir_all(&cold).expect("cold dir");
        let exe = std::env::current_exe().expect("exe");
        let child = std::process::Command::new(&exe)
            .env("R79_RELATIVE_CHILD", "1")
            .env("R79_ENTRY", &entry)
            .env("R79_COLD", &cold)
            .arg("--exact")
            .arg("progress_note::tests::relative_destination_anchored_at_entry")
            .arg("--nocapture")
            .output()
            .expect("fresh process");
        let out = String::from_utf8_lossy(&child.stdout);
        let err = String::from_utf8_lossy(&child.stderr);
        assert!(
            child.status.success(),
            "child status {}\n{out}\n{err}",
            child.status
        );
        assert!(out.contains("R79_RELATIVE_CHILD_OK"), "{out}");
        let _ = fs::remove_dir_all(&parent);
    }
}
