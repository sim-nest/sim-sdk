// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

pub(super) fn execute_projection_check(
    binding: &CheckerBinding,
    invocation: &CheckInvocation,
    evidence: &OperationLocalEvidence,
) -> Result<(CheckerResultId, Vec<CheckObservation>), ProjectionAdmissionAuthorityError> {
    let binding_text = render(binding.id().content_id());
    let subject_text = render(invocation.subject().content_id());
    let request = PackRequest {
        checker: "checker/c-boundary",
        binding: &binding_text,
        subject: &subject_text,
        scope: "boundary/projection-admission",
        evidence,
    };
    match packs::boundary::check(&request) {
        PackVerdict::Pass {
            result,
            observations,
        } => Ok((result, observations)),
        PackVerdict::Refused(failure) => Err(ProjectionAdmissionAuthorityError::Refused(failure)),
        PackVerdict::UnimplementedPack { .. } => {
            Err(ProjectionAdmissionAuthorityError::Unsupported)
        }
    }
}

impl QualifiedProjectionAdmissionCheck {
    /// Returns the exact installed checker binding.
    pub const fn binding(&self) -> &CheckerBinding {
        self.live.binding()
    }

    /// Returns the exact checker invocation.
    pub const fn invocation(&self) -> &CheckInvocation {
        self.live.invocation()
    }

    /// Returns the immutable owner-issued receipt.
    pub const fn receipt(&self) -> &CheckerReceipt {
        self.live.receipt()
    }

    /// Returns the receipt-bound issue-time revocation observation.
    pub const fn issue_observation(&self) -> &CheckerRevocationObservation {
        self.live.issue_observation()
    }

    /// Returns deterministic observations covered by the checker result.
    pub fn observations(&self) -> &[CheckObservation] {
        &self.observations
    }

    /// Returns the exact independently verified support-definition identity.
    pub const fn support_definition(&self) -> &ContentId {
        &self.support_definition
    }

    /// Reobserves currentness from the exact live owner and verifies the receipt.
    pub fn verify_current(
        &self,
        authority: &ProjectionAdmissionAuthority,
    ) -> Result<CheckerRevocationObservation, ProjectionAdmissionAuthorityError> {
        Ok(self.live.verify_current(&authority.live)?)
    }

    /// Runs an action while the owner holds this exact receipt current.
    pub fn while_current<T>(
        &self,
        authority: &ProjectionAdmissionAuthority,
        action: impl FnOnce() -> T,
    ) -> Result<T, ProjectionAdmissionAuthorityError> {
        Ok(self.live.while_current(&authority.live, action)?)
    }

    /// Runs a parent-side native continuation while D, A/B, both reviews,
    /// hostile runs, and confinement all remain current.
    ///
    /// The canonical child protocol places its callback inside the retained
    /// actual-C guard as well. This method deliberately cannot accept a
    /// serialized child-current identity as a substitute for that per-operation
    /// remote guard.
    pub fn while_parent_production_current<T>(
        &self,
        authority: &ProjectionAdmissionAuthority,
        parent: &ProjectionParentPreparation,
        source_review: &QualifiedProjectionSourceReview,
        source_authority: &ProjectionSourceReviewAuthority,
        compiler_review: &QualifiedProjectionCompilerReview,
        compiler_authority: &ProjectionCompilerReviewAuthority,
        action: impl FnOnce() -> T,
    ) -> Result<T, ProjectionAdmissionAuthorityError> {
        self.while_current(authority, || {
            parent.while_parent_reviews_current(
                source_review,
                source_authority,
                compiler_review,
                compiler_authority,
                action,
            )
        })?
    }

    pub(crate) fn while_parent_exchange_then(
        &self,
        authority: &ProjectionAdmissionAuthority,
        custody: ProjectionParentCustody<'_>,
        exchange: &UbuntuProjectionParentExchange,
        operation: impl FnOnce(
            &ProjectionConfinementObservation<'_>,
            &UbuntuProjectionGuardedExchange<'_>,
        ) -> Result<(), ProjectionAdmissionAuthorityError>,
        commit: impl FnOnce(
            &UbuntuProjectionGuardedExchange<'_>,
        ) -> Result<(), ProjectionAdmissionAuthorityError>,
    ) -> Result<(), ProjectionAdmissionAuthorityError> {
        self.while_current(authority, || {
            custody.parent.while_parent_reviews_exchange_then(
                custody.source_review,
                custody.source_authority,
                custody.compiler_review,
                custody.compiler_authority,
                exchange,
                operation,
                commit,
            )
        })?
    }
}

pub(super) fn verify_invocation(
    invocation: &CheckInvocation,
    evidence: &OperationLocalEvidence,
    support_definition: &OperationLocalSupportDefinition,
) -> Result<(), ProjectionAdmissionAuthorityError> {
    verify_projection_support(evidence, support_definition)?;
    let spec = projection_spec()?;
    let binding = spec.native_projection_binding()?;
    let inputs = projection_check_inputs(evidence, support_definition)?;
    if invocation.binding() != binding.id()
        || invocation.checker_code() != &spec.checker_code_id()?
        || invocation.pack() != &spec.pack_id()?
        || invocation.scope() != &CheckScopeId::from_text("boundary/projection-admission")?
        || invocation.subject() != inputs.subject()
        || invocation.input_closure() != inputs.invocation_input()
    {
        return Err(ProjectionAdmissionAuthorityError::Unsupported);
    }
    Ok(())
}

pub(super) fn verify_projection_support(
    evidence: &OperationLocalEvidence,
    support_definition: &OperationLocalSupportDefinition,
) -> Result<(), ProjectionAdmissionAuthorityError> {
    support_definition
        .verify_identity_evidence(evidence)
        .map_err(|_| ProjectionAdmissionAuthorityError::Unsupported)?;
    let required = crate::packs::boundary::PROJECTION_ADMISSION_FACTS;
    if support_definition.members().len() != required.len()
        || required
            .into_iter()
            .any(|name| !support_definition.members().contains_key(name))
        || support_definition
            .members()
            .values()
            .collect::<BTreeSet<_>>()
            .len()
            != required.len()
    {
        return Err(ProjectionAdmissionAuthorityError::Unsupported);
    }
    Ok(())
}

pub(crate) fn projection_check_inputs(
    evidence: &OperationLocalEvidence,
    support_definition: &OperationLocalSupportDefinition,
) -> Result<SupportedCheckInputs, ConformanceError> {
    SupportedCheckInputs::new(
        evidence.subject_id()?,
        evidence.input_closure_id()?,
        support_definition.identity().clone(),
    )
}

pub(super) fn projection_support_id(
    invocation: &CheckInvocation,
    support_definition: &OperationLocalSupportDefinition,
) -> Result<EvidenceSetId, ConformanceError> {
    EvidenceSetId::from_fields(vec![
        (
            Symbol::qualified("conformance", "projection-invocation"),
            invocation.id().to_datum(),
        ),
        (
            Symbol::qualified("conformance", "projection-support-definition"),
            content_id_datum(support_definition.identity()),
        ),
        (
            Symbol::qualified("conformance", "projection-support-members"),
            Datum::Vector(
                support_definition
                    .members()
                    .iter()
                    .map(|(name, identity)| Datum::Node {
                        tag: Symbol::qualified("conformance", "projection-support-member-v1"),
                        fields: vec![
                            (
                                Symbol::qualified("conformance", "name"),
                                Datum::String(name.clone()),
                            ),
                            (
                                Symbol::qualified("conformance", "identity"),
                                content_id_datum(identity),
                            ),
                        ],
                    })
                    .collect(),
            ),
        ),
    ])
}

pub(super) fn projection_provenance_id(
    invocation: &CheckInvocation,
    support_definition: &OperationLocalSupportDefinition,
) -> Result<EvidenceProvenanceId, ConformanceError> {
    EvidenceProvenanceId::from_fields(vec![
        (
            Symbol::qualified("projection", "checker-invocation"),
            invocation.id().to_datum(),
        ),
        (
            Symbol::qualified("projection", "owner-support-definition"),
            content_id_datum(support_definition.identity()),
        ),
    ])
}

pub(super) fn render(id: &ContentId) -> String {
    let digest = id
        .bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("{}:{digest}", id.algorithm.as_qualified_str())
}
