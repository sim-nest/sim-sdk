// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

pub(super) fn source_review_binding() -> Result<CheckerBinding, ConformanceError> {
    let scope = CheckScopeId::from_text(REVIEW_SCOPE)?;
    let template = CheckTemplate::new(
        "sim_conformance_packs::ProjectionParentPreparation::issue_reviews".into(),
        vec![
            CheckArgument::Literal(REVIEW_CHECKER.into()),
            CheckArgument::BindingSlot,
            CheckArgument::SubjectSlot,
            CheckArgument::ScopeSlot,
        ],
        WorkingDirectoryPolicyId::from_text("call/no-working-directory")?,
        EnvironmentPolicyId::from_text("call/retained-build-custody-v1")?,
        OutputShapeId::from_text("check/result-v1")?,
    )?;
    CheckerBinding::new(
        REVIEW_CHECKER.into(),
        OwnerBindingId::from_fields(vec![(
            Symbol::qualified("projection", "owner"),
            Datum::String("sim-sdk/sim-conformance-packs".into()),
        )])?,
        "sim_conformance_packs::ProjectionParentReviewSession/source".into(),
        vec![pack_id()?],
        OutputShapeId::from_text("check/receipt-v1")?,
        owner_revocation_source()?,
        CommandId::from_text(
            "cargo fmt --all --check && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo doc --workspace --no-deps && cargo clippy --workspace --all-features --all-targets -- -D warnings && cargo test --workspace --all-features",
        )?,
        CommandId::from_text("cargo run -p xtask -- simdoc --check")?,
        BTreeSet::from([scope]),
        template,
    )
}

pub(super) fn source_review_invocation(
    binding: &CheckerBinding,
    snapshot: &ReviewedProjectionSource,
) -> Result<CheckInvocation, ConformanceError> {
    binding.instantiate(
        checker_code_id()?,
        pack_id()?,
        subject_id(snapshot)?,
        CheckScopeId::from_text(REVIEW_SCOPE)?,
        input_closure_id(snapshot)?,
    )
}

fn checker_code_id() -> Result<ProofCodeId, ConformanceError> {
    ProofCodeId::from_text(&format!(
        "sim-conformance-packs@{};build-inputs-sha256={}",
        env!("CARGO_PKG_VERSION"),
        env!("SIM_CONFORMANCE_PACKS_BUILD_INPUTS_SHA256")
    ))
}

fn pack_id() -> Result<ConformancePackId, ConformanceError> {
    ConformancePackId::from_text(REVIEW_PACK)
}

pub(super) fn policy_id() -> Result<PolicyId, ConformanceError> {
    PolicyId::from_fields(vec![
        (
            Symbol::qualified("projection", "policy"),
            Datum::String(REVIEW_POLICY.into()),
        ),
        (
            Symbol::qualified("projection", "checker-code"),
            checker_code_id()?.to_datum(),
        ),
    ])
}

fn subject_id(snapshot: &ReviewedProjectionSource) -> Result<CheckedSubjectId, ConformanceError> {
    CheckedSubjectId::from_fields(vec![
        (
            Symbol::qualified("projection", "request"),
            content_id_datum(&snapshot.request),
        ),
        (
            Symbol::qualified("projection", "source"),
            implementation_datum(snapshot),
        ),
        (
            Symbol::qualified("projection", "artifact"),
            content_id_datum(&snapshot.artifact),
        ),
        (
            Symbol::qualified("projection", "build-receipt"),
            content_id_datum(&snapshot.build_receipt),
        ),
    ])
}

fn input_closure_id(
    snapshot: &ReviewedProjectionSource,
) -> Result<CheckInputClosureId, ConformanceError> {
    CheckInputClosureId::from_fields(vec![
        (
            Symbol::qualified("projection", "invocation"),
            content_id_datum(&snapshot.invocation),
        ),
        (
            Symbol::qualified("projection", "readable-inputs"),
            content_id_datum(&snapshot.readable_inputs),
        ),
        (
            Symbol::qualified("projection", "consumed-input-ledger"),
            content_id_datum(&snapshot.consumed_inputs),
        ),
        (
            Symbol::qualified("projection", "consumed-inputs"),
            consumed_inputs_datum(snapshot),
        ),
        (
            Symbol::qualified("projection", "artifact"),
            content_id_datum(&snapshot.artifact),
        ),
        (
            Symbol::qualified("projection", "build-receipt"),
            content_id_datum(&snapshot.build_receipt),
        ),
    ])
}

pub(super) fn result_id(
    snapshot: &ReviewedProjectionSource,
) -> Result<CheckerResultId, ConformanceError> {
    CheckerResultId::from_fields(vec![
        (
            Symbol::qualified("projection", "verdict"),
            Datum::String("accepted".into()),
        ),
        (
            Symbol::qualified("projection", "policy"),
            policy_id()?.to_datum(),
        ),
        (
            Symbol::qualified("projection", "subject"),
            subject_id(snapshot)?.to_datum(),
        ),
    ])
}

pub(super) fn provenance_id(
    snapshot: &ReviewedProjectionSource,
) -> Result<EvidenceProvenanceId, ConformanceError> {
    EvidenceProvenanceId::from_fields(vec![
        (
            Symbol::qualified("projection", "build-receipt"),
            content_id_datum(&snapshot.build_receipt),
        ),
        (
            Symbol::qualified("projection", "review-code"),
            checker_code_id()?.to_datum(),
        ),
    ])
}

pub(super) fn support_id(
    snapshot: &ReviewedProjectionSource,
) -> Result<EvidenceSetId, ConformanceError> {
    EvidenceSetId::from_fields(vec![
        (
            Symbol::qualified("projection", "consumed-input-ledger"),
            content_id_datum(&snapshot.consumed_inputs),
        ),
        (
            Symbol::qualified("projection", "consumed-inputs"),
            consumed_inputs_datum(snapshot),
        ),
        (
            Symbol::qualified("projection", "implementation"),
            implementation_datum(snapshot),
        ),
    ])
}

fn implementation_datum(snapshot: &ReviewedProjectionSource) -> Datum {
    Datum::Vector(
        snapshot
            .inputs
            .iter()
            .filter(|input| input.role == ReviewedInputRole::RustSource)
            .map(|input| Datum::Node {
                tag: Symbol::qualified("projection", "reviewed-rust-input-v2"),
                fields: vec![
                    (Symbol::new("owner"), reviewed_owner_datum(input)),
                    (Symbol::new("path"), Datum::String(input.path.clone())),
                    (Symbol::new("content"), content_id_datum(&input.content)),
                ],
            })
            .collect(),
    )
}

pub(super) fn consumed_inputs_datum(snapshot: &ReviewedProjectionSource) -> Datum {
    Datum::Vector(
        snapshot
            .inputs
            .iter()
            .map(|input| Datum::Node {
                tag: Symbol::qualified("projection", "reviewed-consumed-input-v2"),
                fields: vec![
                    (Symbol::new("owner"), reviewed_owner_datum(input)),
                    (Symbol::new("path"), Datum::String(input.path.clone())),
                    (Symbol::new("content"), content_id_datum(&input.content)),
                    (
                        Symbol::new("role"),
                        Datum::String(input.role.label().into()),
                    ),
                ],
            })
            .collect(),
    )
}

fn reviewed_owner_datum(input: &ReviewedConsumedInput) -> Datum {
    match &input.immutable_resource {
        Some((guest_path, source)) => Datum::Node {
            tag: Symbol::qualified("projection", "reviewed-immutable-owner-v1"),
            fields: vec![
                (Symbol::new("guest-path"), Datum::String(guest_path.clone())),
                (Symbol::new("source"), Datum::String(source.clone())),
            ],
        },
        None => Datum::Symbol(Symbol::qualified(
            "projection-input-owner",
            origin_label(input.origin),
        )),
    }
}

pub(super) fn request_datum(request: &NativeBuildRequest) -> Result<Datum, ConformanceError> {
    let artifact = match &request.artifact {
        NativeArtifactTarget::DynamicLibrary { expected_library } => Datum::Node {
            tag: Symbol::qualified("projection", "dynamic-library-target-v1"),
            fields: vec![(
                Symbol::new("library"),
                Datum::Symbol(expected_library.clone()),
            )],
        },
        NativeArtifactTarget::Executable { binary } => Datum::Node {
            tag: Symbol::qualified("projection", "executable-target-v1"),
            fields: vec![(Symbol::new("binary"), Datum::String(binary.clone()))],
        },
    };
    Ok(Datum::Node {
        tag: Symbol::qualified("projection", "native-build-request-v1"),
        fields: vec![
            (
                Symbol::new("source"),
                Datum::String(request.source_mount.clone()),
            ),
            (
                Symbol::new("manifest"),
                Datum::String(request.manifest.clone()),
            ),
            (
                Symbol::new("package"),
                Datum::String(request.package.clone()),
            ),
            (
                Symbol::new("features"),
                Datum::Vector(
                    request
                        .features
                        .iter()
                        .cloned()
                        .map(Datum::String)
                        .collect(),
                ),
            ),
            (Symbol::new("artifact"), artifact),
            (
                Symbol::new("toolchain"),
                Datum::String(request.toolchain.content.clone()),
            ),
            (
                Symbol::new("cargo"),
                Datum::String(request.toolchain.cargo_program.clone()),
            ),
            (
                Symbol::new("environment"),
                Datum::Vector(
                    request
                        .toolchain
                        .environment
                        .iter()
                        .map(|(name, value)| Datum::Node {
                            tag: Symbol::qualified("projection", "environment-binding-v1"),
                            fields: vec![
                                (Symbol::new("name"), Datum::String(name.clone())),
                                (Symbol::new("value"), Datum::String(value.clone())),
                            ],
                        })
                        .collect(),
                ),
            ),
        ],
    })
}
