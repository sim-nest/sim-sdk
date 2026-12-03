// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Neutral owner-issued review of retained compiler-semantic observations.
//!
//! Raw analyzer JSON remains descriptive. This module can issue support only
//! while the exact build, authenticated report channel, and live Ubuntu image
//! observation are held together and the closed v2 classification contract is
//! independently recomputed.

#[path = "projection_compiler_review/json_fields.rs"]
mod json_fields;
use json_fields::*;
#[path = "projection_compiler_review/receipt.rs"]
mod receipt;
use receipt::*;
#[path = "projection_compiler_review/report.rs"]
mod report;
use report::*;
#[path = "projection_compiler_review/routes.rs"]
mod routes;
use routes::*;

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fmt,
};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sim_conformance_core::{
    CheckArgument, CheckInputClosureId, CheckInvocation, CheckScopeId, CheckTemplate,
    CheckedSubjectId, CheckerBinding, CheckerReceipt, CheckerResultId,
    CheckerRevocationObservation, CommandId, ConformanceError, ConformancePackId,
    EnvironmentPolicyId, EvidenceGrade, EvidenceProvenanceId, EvidenceSetId, LiveCheckerAuthority,
    LiveCheckerError, LiveCheckerIssuer, LiveCheckerOwner, LiveCheckerReceipt, OutputShapeId,
    OwnerBindingId, PolicyId, ProofCodeId, WorkingDirectoryPolicyId, content_id_datum,
};
use sim_kernel::{ContentId, Datum, Symbol};
use sim_lib_hotload::{
    CurrentProjectionBuildReview, NativeBuildRequest, ProjectionBuildReviewInput,
    ProjectionCompilerSemanticSelection, ProjectionCompilerUnitRoute,
};
use sim_platform_ubuntu_pc::ProjectionConfinementObservation;

use crate::owner_revocation_source;

const SCHEMA: &str = "sim-rustc-projection-semantics-v4";
const TAXONOMY: &str = "sim-rustc-projection-mir-operations-v1";
const CLASSIFICATION_POLICY: &str = "sim-projection-local-slice-policy-v1";
const REVIEW_SCOPE: &str = "boundary/projection-compiler-semantics";
const REVIEW_CHECKER: &str = "checker/projection-compiler-semantics";
const REVIEW_PACK: &str = "pack/projection-compiler-semantics-v1";
const MAX_REPORT_BYTES: usize = 8 * 1024 * 1024;
const MAX_REPORTS: usize = 16_384;
const MAX_EDGES: usize = 131_072;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Disposition {
    Allow,
    RefuseLocalSlice,
}

const POLICY: &[(&str, Disposition)] = &[
    ("mono-item.function", Disposition::Allow),
    ("mono-item.static", Disposition::RefuseLocalSlice),
    ("mono-item.global-assembly", Disposition::RefuseLocalSlice),
    ("instance.mir-body", Disposition::Allow),
    (
        "instance.external-summary-missing",
        Disposition::RefuseLocalSlice,
    ),
    ("instance-kind.item", Disposition::Allow),
    ("instance-kind.intrinsic", Disposition::RefuseLocalSlice),
    ("instance-kind.vtable-shim", Disposition::RefuseLocalSlice),
    ("instance-kind.reify-shim", Disposition::RefuseLocalSlice),
    (
        "instance-kind.function-pointer-shim",
        Disposition::RefuseLocalSlice,
    ),
    ("instance-kind.virtual", Disposition::RefuseLocalSlice),
    (
        "instance-kind.closure-once-shim",
        Disposition::RefuseLocalSlice,
    ),
    (
        "instance-kind.coroutine-closure-shim",
        Disposition::RefuseLocalSlice,
    ),
    (
        "instance-kind.thread-local-shim",
        Disposition::RefuseLocalSlice,
    ),
    (
        "instance-kind.future-drop-poll-shim",
        Disposition::RefuseLocalSlice,
    ),
    ("instance-kind.drop-glue", Disposition::RefuseLocalSlice),
    ("instance-kind.clone-shim", Disposition::RefuseLocalSlice),
    (
        "instance-kind.function-pointer-address-shim",
        Disposition::RefuseLocalSlice,
    ),
    (
        "instance-kind.async-drop-glue-constructor",
        Disposition::RefuseLocalSlice,
    ),
    (
        "instance-kind.async-drop-glue",
        Disposition::RefuseLocalSlice,
    ),
    ("statement.assign", Disposition::Allow),
    ("statement.fake-read", Disposition::Allow),
    ("statement.set-discriminant", Disposition::Allow),
    ("statement.storage-live", Disposition::Allow),
    ("statement.storage-dead", Disposition::Allow),
    ("statement.retag", Disposition::Allow),
    ("statement.place-mention", Disposition::Allow),
    ("statement.ascribe-user-type", Disposition::Allow),
    ("statement.coverage", Disposition::Allow),
    ("statement.intrinsic-assume", Disposition::RefuseLocalSlice),
    (
        "statement.intrinsic-copy-nonoverlapping",
        Disposition::RefuseLocalSlice,
    ),
    ("statement.const-eval-counter", Disposition::Allow),
    (
        "statement.backward-incompatible-drop-hint",
        Disposition::Allow,
    ),
    ("statement.nop", Disposition::Allow),
    ("rvalue.use", Disposition::Allow),
    ("rvalue.repeat", Disposition::Allow),
    ("rvalue.reference", Disposition::Allow),
    (
        "rvalue.thread-local-reference",
        Disposition::RefuseLocalSlice,
    ),
    ("rvalue.raw-pointer", Disposition::RefuseLocalSlice),
    ("rvalue.cast-value", Disposition::Allow),
    ("rvalue.cast-pointer", Disposition::RefuseLocalSlice),
    ("rvalue.cast-transmute", Disposition::RefuseLocalSlice),
    ("rvalue.binary-value", Disposition::Allow),
    ("rvalue.binary-unchecked", Disposition::RefuseLocalSlice),
    (
        "rvalue.binary-pointer-offset",
        Disposition::RefuseLocalSlice,
    ),
    ("rvalue.unary-value", Disposition::Allow),
    (
        "rvalue.unary-pointer-metadata",
        Disposition::RefuseLocalSlice,
    ),
    ("rvalue.discriminant", Disposition::Allow),
    ("rvalue.aggregate", Disposition::Allow),
    ("rvalue.copy-for-deref", Disposition::Allow),
    ("rvalue.unsafe-binder", Disposition::RefuseLocalSlice),
    ("place.inspected", Disposition::Allow),
    (
        "place.raw-pointer-dereference",
        Disposition::RefuseLocalSlice,
    ),
    ("terminator.goto", Disposition::Allow),
    ("terminator.switch-int", Disposition::Allow),
    ("terminator.unwind-resume", Disposition::RefuseLocalSlice),
    ("terminator.unwind-terminate", Disposition::RefuseLocalSlice),
    ("terminator.return", Disposition::Allow),
    ("terminator.unreachable", Disposition::Allow),
    ("terminator.call", Disposition::Allow),
    ("terminator.tail-call", Disposition::Allow),
    ("terminator.drop", Disposition::Allow),
    ("terminator.assert", Disposition::RefuseLocalSlice),
    ("terminator.yield", Disposition::RefuseLocalSlice),
    ("terminator.coroutine-drop", Disposition::RefuseLocalSlice),
    ("terminator.false-edge", Disposition::Allow),
    ("terminator.false-unwind", Disposition::Allow),
    ("terminator.inline-assembly", Disposition::RefuseLocalSlice),
    ("call-target.direct", Disposition::Allow),
    ("call-target.trait", Disposition::Allow),
    ("call-target.vtable", Disposition::RefuseLocalSlice),
    ("call-target.intrinsic", Disposition::RefuseLocalSlice),
    ("call-target.foreign", Disposition::RefuseLocalSlice),
    ("call-target.unsafe", Disposition::RefuseLocalSlice),
    ("call-target.ambient", Disposition::RefuseLocalSlice),
    (
        "call-target.external-summary-missing",
        Disposition::RefuseLocalSlice,
    ),
    (
        "call-target.unresolved-function-pointer-or-dynamic",
        Disposition::RefuseLocalSlice,
    ),
    (
        "call-target.unresolved-instance",
        Disposition::RefuseLocalSlice,
    ),
    (
        "call-target.resolution-failed",
        Disposition::RefuseLocalSlice,
    ),
    ("drop-target.trivial", Disposition::Allow),
    ("drop-target.effectful", Disposition::RefuseLocalSlice),
];

/// Failure while issuing or observing compiler-semantic qualification.
#[derive(Debug)]
pub enum ProjectionCompilerReviewError {
    /// Canonical checker identity construction failed.
    Conformance(ConformanceError),
    /// The neutral checker owner is dead, foreign, stale, or revoked.
    Authority(LiveCheckerError),
    /// The retained build/report owner is unavailable.
    BuildUnavailable(String),
    /// A raw report or closed classification record is malformed or substituted.
    ReportUnavailable(String),
    /// The live executing-image join differs from the reviewed build.
    PlatformMismatch(&'static str),
    /// Exact semantic closure is incomplete under the selected policy.
    SemanticUnavailable(&'static str),
    /// A receipt, build owner, report set, or live platform observation was substituted.
    Substituted(&'static str),
}

impl fmt::Display for ProjectionCompilerReviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for ProjectionCompilerReviewError {}
impl From<ConformanceError> for ProjectionCompilerReviewError {
    fn from(e: ConformanceError) -> Self {
        Self::Conformance(e)
    }
}
impl From<LiveCheckerError> for ProjectionCompilerReviewError {
    fn from(e: LiveCheckerError) -> Self {
        Self::Authority(e)
    }
}

#[derive(Debug)]
pub(crate) struct ProjectionCompilerReviewOwner {
    live: LiveCheckerOwner,
    issuer: LiveCheckerIssuer,
}

/// Weak currentness handle for one exact compiler-semantic checker generation.
#[derive(Clone, Debug)]
pub struct ProjectionCompilerReviewAuthority {
    live: LiveCheckerAuthority,
}

/// Nonserializable qualification of one exact held build/report/platform join.
pub struct QualifiedProjectionCompilerReview {
    live: LiveCheckerReceipt,
    build: ProjectionBuildReviewInput,
    snapshot: ReviewedCompilerSemantics,
}

impl fmt::Debug for QualifiedProjectionCompilerReview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QualifiedProjectionCompilerReview")
            .field("invocation", self.live.invocation().id())
            .field("build_receipt", &self.snapshot.build_receipt)
            .finish_non_exhaustive()
    }
}

impl ProjectionCompilerReviewOwner {
    pub(crate) fn boot(generation: ContentId) -> Result<Self, ProjectionCompilerReviewError> {
        let (live, issuer) = LiveCheckerOwner::boot(generation, checker_binding()?, policy_id()?);
        Ok(Self { live, issuer })
    }

    pub(crate) fn authority(&self) -> ProjectionCompilerReviewAuthority {
        ProjectionCompilerReviewAuthority {
            live: self.live.authority(),
        }
    }

    pub(crate) fn review_and_issue(
        &self,
        build: &ProjectionBuildReviewInput,
        platform: &ProjectionConfinementObservation<'_>,
    ) -> Result<QualifiedProjectionCompilerReview, ProjectionCompilerReviewError> {
        let snapshot = observe_and_review(build, platform)?;
        let binding = checker_binding()?;
        let invocation = invocation(&binding, &snapshot)?;
        self.live.mark_current(&invocation)?;
        let live = self.issuer.issue(
            invocation,
            result_id(&snapshot)?,
            EvidenceGrade::Reproducible,
            provenance_id(&snapshot)?,
            support_id(&snapshot)?,
        )?;
        let qualified = QualifiedProjectionCompilerReview {
            live,
            build: build.clone(),
            snapshot,
        };
        qualified.verify_current(
            &ProjectionCompilerReviewAuthority {
                live: self.live.authority(),
            },
            platform,
        )?;
        Ok(qualified)
    }

    pub(crate) fn revoke(
        &self,
        review: &QualifiedProjectionCompilerReview,
    ) -> Result<(), ProjectionCompilerReviewError> {
        self.live.revoke(review.live.invocation())?;
        Ok(())
    }
}

impl ProjectionCompilerReviewAuthority {
    /// Confirms the exact checker generation remains live.
    pub fn ensure_live(&self) -> Result<(), ProjectionCompilerReviewError> {
        self.live.ensure_live().map_err(Into::into)
    }
}

impl QualifiedProjectionCompilerReview {
    /// Returns whether this qualification retains the exact supplied build owner.
    ///
    /// Equal artifact, receipt, or ledger identities cannot substitute a
    /// separately reconstructed owner handle.
    #[must_use]
    pub(crate) fn shares_build_owner(&self, expected: &ProjectionBuildReviewInput) -> bool {
        self.build.shares_owner_with(expected)
    }

    /// Returns the exact owner-issued neutral receipt.
    pub const fn receipt(&self) -> &CheckerReceipt {
        self.live.receipt()
    }
    /// Returns the exact checker invocation.
    pub const fn invocation(&self) -> &CheckInvocation {
        self.live.invocation()
    }
    /// Returns the receipt-bound issue-time revocation observation.
    pub const fn issue_observation(&self) -> &CheckerRevocationObservation {
        self.live.issue_observation()
    }

    /// Returns the exact reviewed build receipt identity.
    pub const fn build_receipt(&self) -> &ContentId {
        &self.snapshot.build_receipt
    }

    /// Returns the exact reviewed artifact identity.
    pub const fn artifact(&self) -> &ContentId {
        &self.snapshot.artifact
    }

    /// Returns the unique final-link unit selected by the retained Cargo owner.
    pub const fn final_unit(&self) -> &ContentId {
        &self.snapshot.final_unit
    }

    /// Returns the independently recomputed closed-classification identity.
    pub const fn classification(&self) -> &ContentId {
        &self.snapshot.classification
    }

    /// Returns the reviewed subject identity for the parent admission join.
    pub fn subject(&self) -> &CheckedSubjectId {
        self.live.invocation().subject()
    }

    /// Re-enters checker, build/report, and supplied live platform custody.
    pub fn verify_current(
        &self,
        authority: &ProjectionCompilerReviewAuthority,
        platform: &ProjectionConfinementObservation<'_>,
    ) -> Result<(), ProjectionCompilerReviewError> {
        self.live.verify_current(&authority.live)?;
        let current = observe_and_review(&self.build, platform)?;
        if current != self.snapshot
            || invocation(self.live.binding(), &current)? != *self.live.invocation()
        {
            return Err(ProjectionCompilerReviewError::Substituted(
                "compiler semantic evidence",
            ));
        }
        Ok(())
    }

    /// Runs an action while checker, build/report, and platform custody remain current.
    pub fn while_current<T>(
        &self,
        authority: &ProjectionCompilerReviewAuthority,
        expected_build: &ProjectionBuildReviewInput,
        platform: &ProjectionConfinementObservation<'_>,
        action: impl FnOnce() -> T,
    ) -> Result<T, ProjectionCompilerReviewError> {
        if !self.build.shares_owner_with(expected_build) {
            return Err(ProjectionCompilerReviewError::Substituted("build owner"));
        }
        let mut action = Some(action);
        let nested = self.live.while_current(&authority.live, || {
            self.build.with_current(|current| {
                let observed = review_current(current, platform)?;
                if observed != self.snapshot {
                    return Err(ProjectionCompilerReviewError::Substituted(
                        "compiler semantic evidence",
                    ));
                }
                Ok(action.take().expect("compiler review action runs once")())
            })
        })?;
        nested.map_err(|e| ProjectionCompilerReviewError::BuildUnavailable(e.to_string()))?
    }

    /// Runs an action while checker liveness, supplied live platform custody,
    /// and the ALREADY-BORROWED current build review stay current, without
    /// itself entering the retained build's currentness guard.
    ///
    /// Callers that also need [`QualifiedProjectionSourceReview`]'s own
    /// currentness for the SAME retained build must acquire that guard exactly
    /// once (via [`ProjectionBuildReviewInput::with_current`]) and pass the
    /// resulting borrow to both reviews through this method -- entering the
    /// guard a second time on the same thread deadlocks, since it wraps a
    /// non-reentrant lock.
    ///
    /// Deliberately `pub(crate)`: this method trusts that `current` was
    /// observed for the exact same retained build owner this review holds,
    /// and does not itself verify that -- only [`projection_authority`]'s own
    /// callers establish that via `shares_build_owner` before calling this.
    /// A caller outside this crate accepting an arbitrary
    /// `CurrentProjectionBuildReview` here could pass one borrowed from an
    /// unrelated build owner and only fail the descriptive snapshot
    /// comparison, not a real ownership check.
    pub(crate) fn while_current_with<T>(
        &self,
        authority: &ProjectionCompilerReviewAuthority,
        current: &CurrentProjectionBuildReview<'_>,
        platform: &ProjectionConfinementObservation<'_>,
        action: impl FnOnce() -> T,
    ) -> Result<T, ProjectionCompilerReviewError> {
        let mut action = Some(action);
        self.live.while_current(&authority.live, || {
            let observed = review_current(current, platform)?;
            if observed != self.snapshot {
                return Err(ProjectionCompilerReviewError::Substituted(
                    "compiler semantic evidence",
                ));
            }
            Ok(action.take().expect("compiler review action runs once")())
        })?
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ReviewedCompilerSemantics {
    selection: ContentId,
    report_channel: ContentId,
    report_set: ContentId,
    classification: ContentId,
    entry_identity: ContentId,
    entry_definition: String,
    final_unit: ContentId,
    artifact: ContentId,
    build_receipt: ContentId,
    input_ledger: ContentId,
    implementation: ContentId,
    complete_build_inputs: ContentId,
    runtime_closure: ContentId,
    platform_generation: ContentId,
    native_confinement: ContentId,
    selected_policy_set: ContentId,
    bound_policy: ContentId,
    selected_policies: ContentId,
    terminal_binding: ContentId,
}

fn observe_and_review(
    build: &ProjectionBuildReviewInput,
    platform: &ProjectionConfinementObservation<'_>,
) -> Result<ReviewedCompilerSemantics, ProjectionCompilerReviewError> {
    build
        .with_current(|current| review_current(current, platform))
        .map_err(|e| ProjectionCompilerReviewError::BuildUnavailable(e.to_string()))?
}

fn review_current(
    current: &CurrentProjectionBuildReview<'_>,
    platform: &ProjectionConfinementObservation<'_>,
) -> Result<ReviewedCompilerSemantics, ProjectionCompilerReviewError> {
    let ledger = current.consumed_build_inputs().map_err(|e| {
        ProjectionCompilerReviewError::BuildUnavailable(format!(
            "consumed-input prerequisite {:?}: {}",
            e.kind(),
            e.detail()
        ))
    })?;
    if platform.implementation() != current.candidate().content.content_id() {
        return Err(ProjectionCompilerReviewError::PlatformMismatch(
            "implementation",
        ));
    }
    if platform.build_receipt() != current.candidate().build_receipt.content_id()
        || platform.build_receipt() != ledger.build_receipt().content_id()
    {
        return Err(ProjectionCompilerReviewError::PlatformMismatch(
            "build receipt",
        ));
    }
    current
        .with_current_bound_compiler_reports(|selection, channel, reports| {
            review_reports(
                selection,
                channel,
                reports,
                current,
                platform,
                ledger.semantic_identity(),
            )
        })
        .map_err(|e| {
            ProjectionCompilerReviewError::BuildUnavailable(format!(
                "compiler report prerequisite {:?}: {}",
                e.kind(),
                e.detail()
            ))
        })?
}

fn review_reports(
    selection: &ProjectionCompilerSemanticSelection,
    channel: &ContentId,
    reports: &[&dyn sim_lib_exec::SandboxCompilerSemanticReport],
    current: &CurrentProjectionBuildReview<'_>,
    platform: &ProjectionConfinementObservation<'_>,
    ledger: &ContentId,
) -> Result<ReviewedCompilerSemantics, ProjectionCompilerReviewError> {
    if selection.unit_schema() != SCHEMA || reports.is_empty() || reports.len() > MAX_REPORTS {
        return Err(ProjectionCompilerReviewError::SemanticUnavailable(
            "exact v3 report set is unavailable",
        ));
    }
    let final_units = selection
        .expected_units()
        .iter()
        .filter(|unit| unit.final_link())
        .collect::<Vec<_>>();
    if final_units.len() != 1 {
        return Err(ProjectionCompilerReviewError::SemanticUnavailable(
            "unique final selected unit is unavailable",
        ));
    }
    let final_unit = route_id(final_units[0])?;
    let mut parsed = Vec::with_capacity(reports.len());
    for report in reports {
        parsed.push(parse_report(*report, selection, current.request())?);
    }
    let report_routes = match_routes(selection, &parsed)?;
    validate_process_set(&parsed)?;
    let entry_report_index = *report_routes
        .get(&selection.entry_unit_index())
        .ok_or_else(|| unavailable("selected entry unit report"))?;
    let entry =
        validate_reachable_closure(selection.entry_definition(), entry_report_index, &parsed)?;
    let entry_identity =
        entry_identity_id(selection.entry_unit(), &parsed[entry_report_index], &entry)?;
    let report_set = report_set_id(&parsed)?;
    let classification = classification_set_id(&parsed)?;
    Ok(ReviewedCompilerSemantics {
        selection: selection
            .canonical_datum()
            .content_id()
            .map_err(|_| ConformanceError::NoncanonicalDatum)?,
        report_channel: channel.clone(),
        report_set,
        classification,
        entry_identity,
        entry_definition: selection.entry_definition().into(),
        final_unit,
        artifact: current.candidate().content.content_id().clone(),
        build_receipt: current.candidate().build_receipt.content_id().clone(),
        input_ledger: ledger.clone(),
        implementation: platform.implementation().clone(),
        complete_build_inputs: platform.complete_build_inputs().clone(),
        runtime_closure: platform.runtime_closure().clone(),
        platform_generation: platform.generation().clone(),
        native_confinement: platform.native_confinement().clone(),
        selected_policy_set: platform.selected_policy_set().clone(),
        bound_policy: platform.bound_policy().clone(),
        selected_policies: Datum::Set(
            platform
                .selected_policies()
                .iter()
                .map(content_id_datum)
                .collect(),
        )
        .content_id()
        .map_err(|_| ConformanceError::NoncanonicalDatum)?,
        terminal_binding: platform.terminal_binding().clone(),
    })
}

#[derive(Clone, Debug)]
struct ParsedReport {
    bytes_sha256: [u8; 32],
    analyzer_sha256: [u8; 32],
    analyzer_pid: u32,
    analyzer_start: u64,
    cargo_pid: u32,
    cargo_start: u64,
    crate_name: String,
    stable_crate_id: String,
    crate_hash: String,
    target: String,
    crate_types: BTreeSet<String>,
    features: BTreeSet<String>,
    source: String,
    entry_matches: Vec<EntryMatch>,
    instances: BTreeMap<String, String>,
    edges: Vec<ParsedEdge>,
    classification: [u8; 32],
}

#[derive(Clone, Debug)]
struct ParsedEdge {
    from: String,
    to: String,
    kind: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct EntryMatch {
    definition: String,
    symbol: String,
}

#[cfg(test)]
#[path = "projection_compiler_review_tests.rs"]
mod tests;
