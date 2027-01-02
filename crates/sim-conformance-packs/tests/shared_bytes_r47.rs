// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};
use sim_conformance_packs::{MemorySubject, PackRequest, PackVerdict, find_pack, packs};

const SUBJECT: &str =
    "core/sha256-datum-v1:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

// The one captured byte set World and the SDK
// release foreign pack both read. Both tests pin
// this exact string by SHA-256.
const SHARED_RECORD: &str = r#"#(world/succession-v1 (change "shade-1") (change-id "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc") (closed "portable") (converge-first 1) (converge-second 0) (deliver-first 1) (deliver-second 0) (effects 0) (holds 0) (input-ids ["cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc" "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"]) (land 1) (linux "absent") (observed 3) (origin "registry") (postimage "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb") (preimage "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa") (project "lantern") (proved 3) (record "change shade-1; project lantern; origin registry; closed portable") (recovery "match") (recovery-reads 2) (resident true) (seal 2) (subprocesses 0))"#;
const SHARED_RECORD_SHA256: &str =
    "af47771870f16ce4404697a549704c3a79abcfdb2bd1123b83a9c7d86de9556f";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn render(id: &sim_kernel::ContentId) -> String {
    let digest = id
        .bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("{}:{digest}", id.algorithm.as_qualified_str())
}

fn request<'a>(evidence: &'a MemorySubject) -> PackRequest<'a> {
    let binding = find_pack("checker/c-release")
        .unwrap()
        .checker_binding()
        .unwrap();
    let binding = Box::leak(Box::new(render(binding.id().content_id())));
    PackRequest {
        checker: "checker/c-release",
        binding,
        subject: SUBJECT,
        scope: "release/nv12-11",
        evidence,
    }
}

fn execute(evidence: &MemorySubject) -> PackVerdict {
    packs::release::check(&request(evidence))
}

fn refusal(verdict: &PackVerdict) -> (String, String) {
    match verdict {
        PackVerdict::Refused(failure) => (failure.code.to_owned(), failure.detail.clone()),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn command(path: &Path) -> MemorySubject {
    MemorySubject::default().with(packs::product::COMMAND_FACT, path.display().to_string())
}

fn pass_value<'a>(verdict: &'a PackVerdict, key: &str) -> &'a str {
    match verdict {
        PackVerdict::Pass { observations, .. } => observations
            .iter()
            .find(|item| item.key == key)
            .unwrap_or_else(|| panic!("missing {key}"))
            .value
            .as_str(),
        other => panic!("expected a pass, got {other:?}"),
    }
}

fn scratch(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("sim-shared-bytes-r47-{name}-{nanos}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_sim(dir: &Path, body: &str) -> PathBuf {
    let path = dir.join("sim");
    std::fs::write(&path, format!("#!/bin/sh\nset -e\n{body}")).unwrap();
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&path, permissions).unwrap();
    path
}

fn init_checkout(dir: &Path) {
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("git init")
            .success()
    );
}

fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}

fn gap() -> String {
    "#(world/succession-gap-v1 (closed \"open\") (effects 0) (reason \"private-branch\") (resident true) (subprocesses 0))".to_owned()
}

fn prepare(name: &str, lantern: &str, harbor: &str, branch: &str) -> (PathBuf, PathBuf) {
    let dir = scratch(name);
    init_checkout(&dir);
    let program = write_sim(&dir, &dispatch(lantern, harbor, branch));
    (dir, program)
}

fn dispatch(lantern: &str, harbor: &str, branch: &str) -> String {
    assert!(!lantern.contains('\''));
    assert!(!harbor.contains('\''));
    assert!(!branch.contains('\''));
    let mut body = String::from(
        "if [ \"$1\" != world ] || [ \"$2\" != succeed ]; then\n  printf '%s\\n' \"unexpected $1 $2\" >&2\n  exit 1\nfi\ncase \"$4\" in\n  shade-1\\ *) ;;\n  *) printf '%s\\n' 'unexpected change' >&2; exit 1 ;;\nesac\n",
    );
    body.push_str(
        "if printf '%s' \"$3\" | grep -q 'branch private'; then\n  kind=branch\n  printf '%s\\n' '",
    );
    body.push_str(branch);
    body.push_str("'\nelif printf '%s' \"$3\" | grep -q 'project harbor'; then\n  kind=harbor\n  printf '%s\\n' '");
    body.push_str(harbor);
    body.push_str("'\nelif printf '%s' \"$3\" | grep -q 'project lantern'; then\n  kind=lantern\n  printf '%s\\n' '");
    body.push_str(lantern);
    body.push_str("'\nelse\n  printf '%s\\n' 'unexpected export' >&2\n  exit 1\nfi\n");
    let log = shell_quote(&std::env::temp_dir().join("unused"));
    let _ = log;
    body
}

#[test]
fn sdk_reads_the_shared_captured_record() {
    assert_eq!(
        hex(&Sha256::digest(SHARED_RECORD.as_bytes())),
        SHARED_RECORD_SHA256,
        "the shared byte set changed"
    );
    let harbor = SHARED_RECORD.replace("lantern", "harbor");
    let (_, program) = prepare("pass", SHARED_RECORD, &harbor, &gap());
    let verdict = execute(&command(&program));
    assert_eq!(
        pass_value(&verdict, "release.foreign.lantern").trim_end(),
        SHARED_RECORD,
        "the SDK projection did not return the shared bytes"
    );
    // One producer exit changed: the SDK projection
    // sees it and refuses.
    let changed = SHARED_RECORD.replacen("(converge-second 0)", "(converge-second 1)", 1);
    let (_, program) = prepare("changed", &changed, &harbor, &gap());
    let (code, detail) = refusal(&execute(&command(&program)));
    assert_eq!(code, "record-mismatch");
    assert_eq!(detail, "converge-second");
}
