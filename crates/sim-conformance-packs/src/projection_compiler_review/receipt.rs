// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

pub(super) fn checker_binding() -> Result<CheckerBinding, ConformanceError> {
    let scope = CheckScopeId::from_text(REVIEW_SCOPE)?;
    let template = CheckTemplate::new(
        "sim_conformance_packs::ProjectionCompilerReviewOwner::review_and_issue".into(),
        vec![
            CheckArgument::Literal(REVIEW_CHECKER.into()),
            CheckArgument::BindingSlot,
            CheckArgument::SubjectSlot,
            CheckArgument::ScopeSlot,
        ],
        WorkingDirectoryPolicyId::from_text("call/no-working-directory")?,
        EnvironmentPolicyId::from_text("call/retained-build-report-platform-custody-v1")?,
        OutputShapeId::from_text("check/result-v1")?,
    )?;
    CheckerBinding::new(
        REVIEW_CHECKER.into(),
        OwnerBindingId::from_fields(vec![(
            Symbol::qualified("projection", "owner"),
            Datum::String("sim-sdk/sim-conformance-packs".into()),
        )])?,
        "sim_conformance_packs::QualifiedProjectionCompilerReview".into(),
        vec![pack_id()?],
        OutputShapeId::from_text("check/receipt-v1")?,
        owner_revocation_source()?,
        CommandId::from_text("cargo test -p sim-conformance-packs projection_compiler_review")?,
        CommandId::from_text("cargo run -p xtask -- simdoc --check")?,
        BTreeSet::from([scope]),
        template,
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
            Datum::String(CLASSIFICATION_POLICY.into()),
        ),
        (
            Symbol::qualified("projection", "taxonomy"),
            Datum::String(TAXONOMY.into()),
        ),
        (
            Symbol::qualified("projection", "checker-code"),
            checker_code_id()?.to_datum(),
        ),
    ])
}
pub(super) fn invocation(
    binding: &CheckerBinding,
    s: &ReviewedCompilerSemantics,
) -> Result<CheckInvocation, ConformanceError> {
    binding.instantiate(
        checker_code_id()?,
        pack_id()?,
        subject_id(s)?,
        CheckScopeId::from_text(REVIEW_SCOPE)?,
        input_id(s)?,
    )
}
fn subject_id(s: &ReviewedCompilerSemantics) -> Result<CheckedSubjectId, ConformanceError> {
    CheckedSubjectId::from_fields(vec![
        (
            Symbol::qualified("projection", "artifact"),
            content_id_datum(&s.artifact),
        ),
        (
            Symbol::qualified("projection", "build-receipt"),
            content_id_datum(&s.build_receipt),
        ),
        (
            Symbol::qualified("projection", "selection"),
            content_id_datum(&s.selection),
        ),
    ])
}
fn input_id(s: &ReviewedCompilerSemantics) -> Result<CheckInputClosureId, ConformanceError> {
    CheckInputClosureId::from_fields(snapshot_fields(s))
}
pub(super) fn result_id(
    s: &ReviewedCompilerSemantics,
) -> Result<CheckerResultId, ConformanceError> {
    CheckerResultId::from_fields(vec![
        (
            Symbol::qualified("projection", "verdict"),
            Datum::String("accepted".into()),
        ),
        (
            Symbol::qualified("projection", "subject"),
            subject_id(s)?.to_datum(),
        ),
        (
            Symbol::qualified("projection", "classification"),
            content_id_datum(&s.classification),
        ),
    ])
}
pub(super) fn provenance_id(
    s: &ReviewedCompilerSemantics,
) -> Result<EvidenceProvenanceId, ConformanceError> {
    EvidenceProvenanceId::from_fields(vec![
        (
            Symbol::qualified("projection", "report-channel"),
            content_id_datum(&s.report_channel),
        ),
        (
            Symbol::qualified("projection", "report-set"),
            content_id_datum(&s.report_set),
        ),
        (
            Symbol::qualified("projection", "checker-code"),
            checker_code_id()?.to_datum(),
        ),
    ])
}
pub(super) fn support_id(s: &ReviewedCompilerSemantics) -> Result<EvidenceSetId, ConformanceError> {
    EvidenceSetId::from_fields(snapshot_fields(s))
}
fn snapshot_fields(s: &ReviewedCompilerSemantics) -> Vec<(Symbol, Datum)> {
    [
        ("selection", &s.selection),
        ("report-channel", &s.report_channel),
        ("report-set", &s.report_set),
        ("classification", &s.classification),
        ("entry-identity", &s.entry_identity),
        ("final-unit", &s.final_unit),
        ("artifact", &s.artifact),
        ("build-receipt", &s.build_receipt),
        ("input-ledger", &s.input_ledger),
        ("implementation", &s.implementation),
        ("complete-build-inputs", &s.complete_build_inputs),
        ("runtime-closure", &s.runtime_closure),
        ("platform-generation", &s.platform_generation),
        ("native-confinement", &s.native_confinement),
        ("selected-policy-set", &s.selected_policy_set),
        ("bound-policy", &s.bound_policy),
        ("selected-policies", &s.selected_policies),
        ("terminal-binding", &s.terminal_binding),
    ]
    .into_iter()
    .map(|(n, id)| (Symbol::qualified("projection", n), content_id_datum(id)))
    .chain(std::iter::once((
        Symbol::qualified("projection", "entry-definition"),
        Datum::String(s.entry_definition.clone()),
    )))
    .collect()
}
