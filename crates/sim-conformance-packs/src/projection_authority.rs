// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Live C-BOUNDARY authority for exact projection-admission checks.

#[path = "projection_authority/qualification.rs"]
mod qualification;
pub(crate) use qualification::projection_check_inputs;
use qualification::*;
#[path = "projection_authority/session.rs"]
mod session;
use session::*;

use std::{collections::BTreeSet, fmt, sync::Arc};

use sim_conformance_core::{
    CheckInvocation, CheckInvocationId, CheckScopeId, CheckedSubjectId, CheckerBinding,
    CheckerBindingId, CheckerReceipt, CheckerResultId, CheckerRevocationObservation,
    ConformanceError, EvidenceGrade, EvidenceProvenanceId, EvidenceSetId, LiveCheckerAuthority,
    LiveCheckerError, LiveCheckerIssuer, LiveCheckerOwner, LiveCheckerReceipt,
    SupportedCheckInputs, content_id_datum,
};
use sim_kernel::{ContentId, Datum, Symbol};
use sim_lib_hotload::ProjectionBuildReviewInput;
use sim_platform_linux::ExecutingProjectionImage;
use sim_platform_ubuntu_pc::{
    ProjectionConfinementObservation, ProjectionConfinementOwner, ProjectionTerminalObservation,
    UbuntuProjectionGuardedExchange, UbuntuProjectionParentExchange,
    VerifiedProjectionBoundaryRuns,
};
use sim_projection_admission_protocol::ProjectionAdmissionProtocolError;
use sim_run_core::CliError;

use crate::projection_admission_policy_id;
use crate::projection_compiler_review::ProjectionCompilerReviewOwner;
use crate::projection_source_review::ProjectionSourceReviewOwner;
use crate::revocation::projection_spec;
use crate::{
    CheckObservation, OperationLocalEvidence, OperationLocalSupportDefinition, PackFailure,
    PackRequest, PackVerdict, ProjectionCompilerReviewAuthority, ProjectionCompilerReviewError,
    ProjectionSourceReviewAuthority, ProjectionSourceReviewError,
    QualifiedProjectionCompilerReview, QualifiedProjectionSourceReview, packs,
};

#[path = "projection_native_admission.rs"]
mod native;
pub use native::{ProjectionNativeAdmissionAttempt, ProjectionNativeOperationService};
pub use sim_projection_admission_protocol::{
    ActivatedProjectionAdmissionSession, ProjectionChildFactoryObservation,
    ProjectionNativeAdmission, ProjectionNativeAdmissionOffer, ProjectionNativeAdmissionPhase,
};

/// Failure while preparing, issuing, or observing projection support.
#[derive(Debug)]
pub enum ProjectionAdmissionAuthorityError {
    /// The canonical native producer/reader protocol refused its input.
    Protocol(ProjectionAdmissionProtocolError),
    /// A neutral conformance identity was invalid.
    Conformance(ConformanceError),
    /// The live owner refused issuance or currentness.
    Authority(LiveCheckerError),
    /// The C-BOUNDARY checker refused the supplied evidence.
    Refused(PackFailure),
    /// The invocation was not the exact native projection binding.
    Unsupported,
    /// Independently verified producer records do not match this check.
    ProducerMismatch(&'static str),
    /// A concrete retained producer owner was unavailable, stale, or substituted.
    ProducerUnavailable(String),
    /// The SDK-owned source-review lifecycle refused the exact held build.
    SourceReview(ProjectionSourceReviewError),
    /// The SDK-owned compiler-review lifecycle refused the exact held build.
    CompilerReview(ProjectionCompilerReviewError),
    /// The one-shot parent-review session was already reconciled.
    ParentReviewReconciled,
    /// This parent preparation already issued its sole parent-review session.
    ParentReviewAlreadyIssued,
}

impl fmt::Display for ProjectionAdmissionAuthorityError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Protocol(error) => error.fmt(formatter),
            Self::Conformance(error) => error.fmt(formatter),
            Self::Authority(error) => error.fmt(formatter),
            Self::Refused(failure) => write!(formatter, "{}: {}", failure.code, failure.detail),
            Self::Unsupported => formatter.write_str("unsupported projection checker invocation"),
            Self::ProducerMismatch(role) => {
                write!(
                    formatter,
                    "verified projection producer record mismatches `{role}`"
                )
            }
            Self::ProducerUnavailable(detail) => formatter.write_str(detail),
            Self::SourceReview(error) => error.fmt(formatter),
            Self::CompilerReview(error) => error.fmt(formatter),
            Self::ParentReviewReconciled => {
                formatter.write_str("projection parent-review session is already reconciled")
            }
            Self::ParentReviewAlreadyIssued => {
                formatter.write_str("projection parent already issued its review session")
            }
        }
    }
}

impl std::error::Error for ProjectionAdmissionAuthorityError {}

impl From<ProjectionAdmissionProtocolError> for ProjectionAdmissionAuthorityError {
    fn from(error: ProjectionAdmissionProtocolError) -> Self {
        Self::Protocol(error)
    }
}

impl From<ConformanceError> for ProjectionAdmissionAuthorityError {
    fn from(error: ConformanceError) -> Self {
        Self::Conformance(error)
    }
}

impl From<LiveCheckerError> for ProjectionAdmissionAuthorityError {
    fn from(error: LiveCheckerError) -> Self {
        Self::Authority(error)
    }
}

impl From<ProjectionSourceReviewError> for ProjectionAdmissionAuthorityError {
    fn from(error: ProjectionSourceReviewError) -> Self {
        Self::SourceReview(error)
    }
}

impl From<ProjectionCompilerReviewError> for ProjectionAdmissionAuthorityError {
    fn from(error: ProjectionCompilerReviewError) -> Self {
        Self::CompilerReview(error)
    }
}

/// Exact retained-A subject that a scoped source-review owner must qualify.
///
/// This is a request, not a review receipt. Its fields are private so copied
/// identities cannot become evidence. [`ProjectionParentPreparation::issue_reviews`]
/// inspects the real build under its live guard and binds an independently
/// owned receipt to these exact values.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectionSourceReviewPrerequisite {
    build_receipt: ContentId,
    input_closure: ContentId,
    review_subject: ContentId,
}

impl ProjectionSourceReviewPrerequisite {
    /// Returns the exact independently issued A build receipt to review.
    #[must_use]
    pub const fn build_receipt(&self) -> &ContentId {
        &self.build_receipt
    }

    /// Returns the exact complete A input closure to review.
    #[must_use]
    pub const fn input_closure(&self) -> &ContentId {
        &self.input_closure
    }

    /// Returns the owner-produced readable-input subject to review.
    #[must_use]
    pub const fn review_subject(&self) -> &ContentId {
        &self.review_subject
    }
}

/// Parent-side A/B/confinement/run custody for split native admission.
///
/// This non-cloneable and nonserializable owner consumes the actual B-retained
/// A, Ubuntu confinement owner, and hostile-run corpus. `expected_capture` is a
/// boot-selected routing value only, never actual C or admission evidence.
/// Final code must compare it with actual child C inside the authenticated
/// parent/child currentness exchange.
pub struct ProjectionParentPreparation {
    image: Arc<ExecutingProjectionImage>,
    expected_capture: ContentId,
    confinement: ProjectionConfinementOwner,
    runs: Arc<VerifiedProjectionBoundaryRuns>,
    policies: BTreeSet<ContentId>,
    confinement_policy: ContentId,
    source_review: ProjectionSourceReviewPrerequisite,
    reviews_issued: bool,
}

/// Durable in-memory phase of one SDK-owned parent-review generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectionParentReviewSessionPhase {
    /// Both exact review owners and their receipts remain available to admission.
    Active,
    /// Source review is revoked; compiler review remains owned for retry.
    SourceRevoked,
    /// Both exact review invocations were revoked after terminal reconciliation.
    Reconciled,
}

/// SDK-owned source and compiler review authority for one exact parent preparation.
///
/// This value is deliberately non-cloneable and non-serializable. It retains
/// both strong review owners, their weak observation handles, and both exact
/// qualified build reviews. Downstream code can only borrow those inputs while
/// this session remains active; it cannot select either generation or prolong
/// either owner after the session is dropped.
#[derive(Debug)]
pub struct ProjectionParentReviewSession {
    source_owner: ProjectionSourceReviewOwner,
    source_authority: ProjectionSourceReviewAuthority,
    source: QualifiedProjectionSourceReview,
    compiler_owner: ProjectionCompilerReviewOwner,
    compiler_authority: ProjectionCompilerReviewAuthority,
    compiler: QualifiedProjectionCompilerReview,
    terminal_binding: ContentId,
    phase: ProjectionParentReviewSessionPhase,
}

/// Borrowed, non-serializable parent-review inputs for one native attempt.
///
/// Construction is restricted to an active [`ProjectionParentReviewSession`]
/// after exact parent-owner comparisons. Neither qualified review is cloneable,
/// so this value cannot detach review support from either SDK owner.
pub struct ProjectionParentReviewInputs<'a> {
    source: &'a QualifiedProjectionSourceReview,
    source_authority: &'a ProjectionSourceReviewAuthority,
    compiler: &'a QualifiedProjectionCompilerReview,
    compiler_authority: &'a ProjectionCompilerReviewAuthority,
}

impl<'a> ProjectionParentReviewInputs<'a> {
    /// Borrows the exact owner-issued source-review result.
    #[must_use]
    pub const fn qualified(&self) -> &'a QualifiedProjectionSourceReview {
        self.source
    }

    /// Borrows the weak authority paired with the retained strong owner.
    #[must_use]
    pub const fn authority(&self) -> &'a ProjectionSourceReviewAuthority {
        self.source_authority
    }

    /// Borrows the exact owner-issued compiler-semantic review.
    #[must_use]
    pub const fn compiler(&self) -> &'a QualifiedProjectionCompilerReview {
        self.compiler
    }

    /// Borrows the compiler review's weak authority.
    #[must_use]
    pub const fn compiler_authority(&self) -> &'a ProjectionCompilerReviewAuthority {
        self.compiler_authority
    }
}

#[cfg(test)]
mod source_review_session_tests {
    use super::*;

    #[test]
    fn reconciliation_is_one_shot_and_failure_preserves_active_state() {
        let mut phase = ProjectionParentReviewSessionPhase::Active;
        assert!(
            complete_parent_review_reconciliation(
                &mut phase,
                || Ok(()),
                || Err(ProjectionCompilerReviewError::Authority(
                    LiveCheckerError::Unavailable
                )),
            )
            .is_err()
        );
        assert_eq!(phase, ProjectionParentReviewSessionPhase::SourceRevoked);

        complete_parent_review_reconciliation(
            &mut phase,
            || panic!("source revocation repeated"),
            || Ok(()),
        )
        .unwrap();
        assert_eq!(phase, ProjectionParentReviewSessionPhase::Reconciled);
        assert!(matches!(
            require_active_source_review_phase(phase),
            Err(ProjectionAdmissionAuthorityError::ParentReviewReconciled)
        ));
    }
}

fn canonical_id(tag: &str, identities: &[&ContentId]) -> Result<ContentId, CliError> {
    Datum::Node {
        tag: Symbol::qualified("projection", tag),
        fields: vec![(
            Symbol::new("members"),
            Datum::Vector(
                identities
                    .iter()
                    .map(|identity| content_id_datum(identity))
                    .collect(),
            ),
        )],
    }
    .content_id()
    .map_err(|error| CliError::new(error.to_string()))
}

fn unavailable(detail: impl Into<String>) -> ProjectionAdmissionAuthorityError {
    ProjectionAdmissionAuthorityError::ProducerUnavailable(detail.into())
}

/// Sole strong owner for one neutral C-BOUNDARY checker generation.
///
/// This owner does not retain production A/B/C or platform custody. Its
/// producer-record constructor is test-only; production issuance remains a
/// separate authenticated split-owner integration obligation.
#[derive(Debug)]
pub struct ProjectionAdmissionOwner {
    live: LiveCheckerOwner,
    /// Sole minting handle for this generation. `LiveCheckerOwner::boot`
    /// hands this out exactly once; there is no later method that can
    /// produce a second one, and `LiveCheckerAuthority` (what
    /// [`ProjectionAdmissionOwner::authority`] hands to a consumer) cannot
    /// reach `issue` at all.
    issuer: LiveCheckerIssuer,
}

/// Weak execution/currentness handle for the installed projection checker.
#[derive(Clone, Debug)]
pub struct ProjectionAdmissionAuthority {
    live: LiveCheckerAuthority,
}

/// Opaque, complete producer input for one exact projection check.
///
/// This crate deliberately exposes no constructor. The selected producer
/// integration must first verify the actual source, loaded implementation,
/// retained configuration, confinement and observation records, then add its
/// concrete conversion at this owner boundary. Accepting public semantic ids
/// here would let a caller promote hashes or Boolean fixtures into authority.
/// Until that concrete producer contract is integrated, issuance is therefore
/// typed but fail-closed rather than forgeable.
#[derive(Debug)]
pub struct VerifiedProjectionProducerRecords {
    binding: CheckerBindingId,
    invocation: CheckInvocationId,
    subject: CheckedSubjectId,
    scope: CheckScopeId,
    result: CheckerResultId,
    grade: EvidenceGrade,
    provenance: EvidenceProvenanceId,
    support: EvidenceSetId,
    support_definition: ContentId,
}

impl VerifiedProjectionProducerRecords {
    fn verify(
        &self,
        binding: &CheckerBinding,
        invocation: &CheckInvocation,
        result: &CheckerResultId,
        support_definition: &OperationLocalSupportDefinition,
    ) -> Result<(), ProjectionAdmissionAuthorityError> {
        if &self.binding != binding.id() {
            return Err(ProjectionAdmissionAuthorityError::ProducerMismatch(
                "binding",
            ));
        }
        if &self.invocation != invocation.id() {
            return Err(ProjectionAdmissionAuthorityError::ProducerMismatch(
                "invocation",
            ));
        }
        if &self.subject != invocation.subject() {
            return Err(ProjectionAdmissionAuthorityError::ProducerMismatch(
                "subject",
            ));
        }
        if &self.scope != invocation.scope() {
            return Err(ProjectionAdmissionAuthorityError::ProducerMismatch("scope"));
        }
        if &self.result != result {
            return Err(ProjectionAdmissionAuthorityError::ProducerMismatch(
                "result",
            ));
        }
        if self.grade < EvidenceGrade::Reproducible {
            return Err(ProjectionAdmissionAuthorityError::ProducerMismatch("grade"));
        }
        if self.provenance != projection_provenance_id(invocation, support_definition)? {
            return Err(ProjectionAdmissionAuthorityError::ProducerMismatch(
                "provenance",
            ));
        }
        if &self.support_definition != support_definition.identity() {
            return Err(ProjectionAdmissionAuthorityError::ProducerMismatch(
                "support definition",
            ));
        }
        if self.support != projection_support_id(invocation, support_definition)? {
            return Err(ProjectionAdmissionAuthorityError::ProducerMismatch(
                "support",
            ));
        }
        Ok(())
    }
}

/// Opaque projection result joined to the exact live checker owner.
///
/// Its fields cannot be constructed or replaced by a consumer. The retained
/// weak owner binding makes owner death and foreign generations fail closed.
#[derive(Clone, Debug)]
pub struct QualifiedProjectionAdmissionCheck {
    live: LiveCheckerReceipt,
    observations: Vec<CheckObservation>,
    support_definition: ContentId,
}

#[derive(Clone, Copy)]
pub(crate) struct ProjectionParentCustody<'a> {
    parent: &'a ProjectionParentPreparation,
    source_review: &'a QualifiedProjectionSourceReview,
    source_authority: &'a ProjectionSourceReviewAuthority,
    compiler_review: &'a QualifiedProjectionCompilerReview,
    compiler_authority: &'a ProjectionCompilerReviewAuthority,
}

impl<'a> ProjectionParentCustody<'a> {
    pub(crate) const fn new(
        parent: &'a ProjectionParentPreparation,
        source_review: &'a QualifiedProjectionSourceReview,
        source_authority: &'a ProjectionSourceReviewAuthority,
        compiler_review: &'a QualifiedProjectionCompilerReview,
        compiler_authority: &'a ProjectionCompilerReviewAuthority,
    ) -> Self {
        Self {
            parent,
            source_review,
            source_authority,
            compiler_review,
            compiler_authority,
        }
    }
}

impl ProjectionAdmissionOwner {
    /// Boots one exact installed C-BOUNDARY generation inside the SDK owner.
    ///
    /// Production callers cannot choose this generation. The native admission
    /// session derives it from its platform-owned attempt and complete producer
    /// join; crate-local neutral tests use the same constructor directly.
    pub(crate) fn boot(generation: ContentId) -> Result<Self, ProjectionAdmissionAuthorityError> {
        let binding = projection_spec()?.native_projection_binding()?;
        let (live, issuer) =
            LiveCheckerOwner::boot(generation, binding, projection_admission_policy_id()?);
        Ok(Self { live, issuer })
    }

    /// Issues a weak handle that cannot retain the owner.
    #[must_use]
    pub fn authority(&self) -> ProjectionAdmissionAuthority {
        ProjectionAdmissionAuthority {
            live: self.live.authority(),
        }
    }

    /// Marks the exact prepared invocation current.
    pub fn mark_current(
        &self,
        invocation: &CheckInvocation,
    ) -> Result<(), ProjectionAdmissionAuthorityError> {
        self.live.mark_current(invocation)?;
        Ok(())
    }

    /// Revokes the exact prepared invocation without affecting another subject.
    pub fn revoke(
        &self,
        invocation: &CheckInvocation,
    ) -> Result<(), ProjectionAdmissionAuthorityError> {
        self.live.revoke(invocation)?;
        Ok(())
    }

    /// Executes the exact neutral checker and issues an owner-bound receipt.
    ///
    /// `producer` is intentionally opaque. Only this crate's neutral tests can
    /// currently construct it. A production caller cannot substitute asserted
    /// facts or role-shaped content ids; the authenticated parent/child join
    /// remains a separate explicit integration obligation.
    ///
    /// This is an owner method, not an authority one: minting is reachable
    /// only through the sole [`LiveCheckerIssuer`] returned by
    /// [`LiveCheckerOwner::boot`], which a [`ProjectionAdmissionAuthority`]
    /// handed to an admitted consumer cannot reach.
    pub fn check_and_issue(
        &self,
        invocation: CheckInvocation,
        evidence: &OperationLocalEvidence,
        support_definition: &OperationLocalSupportDefinition,
        producer: VerifiedProjectionProducerRecords,
    ) -> Result<QualifiedProjectionAdmissionCheck, ProjectionAdmissionAuthorityError> {
        verify_projection_support(evidence, support_definition)?;
        verify_invocation(&invocation, evidence, support_definition)?;
        let binding = projection_spec()?.native_projection_binding()?;
        let (result, observations) = execute_projection_check(&binding, &invocation, evidence)?;
        producer.verify(&binding, &invocation, &result, support_definition)?;
        let support_definition = producer.support_definition.clone();
        let live = self.issuer.issue(
            invocation,
            result,
            producer.grade,
            producer.provenance,
            producer.support,
        )?;
        Ok(QualifiedProjectionAdmissionCheck {
            live,
            observations,
            support_definition,
        })
    }
}

impl ProjectionAdmissionAuthority {
    /// Confirms that the exact owner generation remains live.
    pub fn ensure_live(&self) -> Result<(), ProjectionAdmissionAuthorityError> {
        self.live.ensure_live()?;
        Ok(())
    }

    /// Prepares an invocation bound to these exact evidence and support bytes.
    pub fn invocation(
        &self,
        evidence: &OperationLocalEvidence,
        support_definition: &OperationLocalSupportDefinition,
    ) -> Result<CheckInvocation, ProjectionAdmissionAuthorityError> {
        self.live.ensure_live()?;
        verify_projection_support(evidence, support_definition)?;
        let spec = projection_spec()?;
        let inputs = projection_check_inputs(evidence, support_definition)?;
        Ok(spec.native_projection_binding()?.instantiate(
            spec.checker_code_id()?,
            spec.pack_id()?,
            inputs.subject().clone(),
            CheckScopeId::from_text("boundary/projection-admission")?,
            inputs.invocation_input().clone(),
        )?)
    }
}

#[cfg(test)]
pub(super) fn verified_producer_records_for_test(
    invocation: &CheckInvocation,
    result: CheckerResultId,
    grade: EvidenceGrade,
    provenance: EvidenceProvenanceId,
    support: EvidenceSetId,
    support_definition: &OperationLocalSupportDefinition,
) -> VerifiedProjectionProducerRecords {
    VerifiedProjectionProducerRecords {
        binding: invocation.binding().clone(),
        invocation: invocation.id().clone(),
        subject: invocation.subject().clone(),
        scope: invocation.scope().clone(),
        result,
        grade,
        provenance,
        support,
        support_definition: support_definition.identity().clone(),
    }
}

#[cfg(test)]
pub(super) fn projection_support_id_for_test(
    invocation: &CheckInvocation,
    support_definition: &OperationLocalSupportDefinition,
) -> EvidenceSetId {
    projection_support_id(invocation, support_definition).unwrap()
}

#[cfg(test)]
pub(super) fn projection_provenance_id_for_test(
    invocation: &CheckInvocation,
    support_definition: &OperationLocalSupportDefinition,
) -> EvidenceProvenanceId {
    projection_provenance_id(invocation, support_definition).unwrap()
}
