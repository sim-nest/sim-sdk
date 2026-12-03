// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

pub(super) fn activate_inside_current_guard(
    exchange: &impl ParentProtocolExchange,
    deadline: Instant,
    activated: &Activated,
) -> Result<(), ProjectionAdmissionAuthorityError> {
    exchange.revalidate().map_err(native_unavailable)?;
    let activation = activated.identity()?;
    exchange
        .send_frame(&activated.frame()?)
        .map_err(native_unavailable)?;
    let complete = ActivationComplete::from_message(receive_parent_until(exchange, deadline)?)?;
    if complete.attempt() != activated.attempt() || complete.activation() != &activation {
        return Err(unavailable(
            "projection activation completion differs from current activation",
        ));
    }
    exchange.revalidate().map_err(native_unavailable)
}

pub(super) fn verify_child_current(
    offer: &ParentOffer,
    child: &ChildCurrent,
) -> Result<(), ProjectionAdmissionAuthorityError> {
    if child.attempt() != offer.attempt()
        || child.challenge() != offer.challenge()
        || child.implementation() != offer.implementation()
        || child.complete_input_closure() != offer.complete_input_closure()
        || child.capture() != offer.expected_capture()
        || child.policies() != offer.policies()
        || child.verify_composition().is_err()
    {
        return Err(unavailable(
            "authenticated child-current statement differs from parent preparation",
        ));
    }
    Ok(())
}

fn ordered_native_id(
    tag: &str,
    ids: &[ContentId],
) -> Result<ContentId, ProjectionAdmissionAuthorityError> {
    if ids.is_empty() || ids.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(unavailable(
            "projection child owner membership is empty, duplicated, or unordered",
        ));
    }
    canonical_id(tag, &ids.iter().collect::<Vec<_>>())
}

pub(super) fn verify_platform_selection(
    parent: &ProjectionParentPreparation,
    source_review: &QualifiedProjectionSourceReview,
    compiler_review: &QualifiedProjectionCompilerReview,
    platform: &ProjectionConfinementObservation<'_>,
) -> Result<(), ProjectionAdmissionAuthorityError> {
    if platform.implementation() != parent.image.implementation()
        || platform.complete_build_inputs() != parent.image.complete_input_closure()
        || platform.build_receipt() != parent.image.build_receipt()
        || platform.build_receipt() != source_review.build_receipt()
        || platform.build_receipt() != compiler_review.build_receipt()
        || platform.implementation() != compiler_review.artifact()
        || platform.runtime_closure() != parent.image.runtime_closure()
        || platform.selected_policies() != &parent.policies
        || platform.bound_policy() != &parent.confinement_policy
        || parent.runs.native_program() != platform.implementation()
    {
        return Err(unavailable(
            "platform confinement observation differs from retained projection owners",
        ));
    }
    Ok(())
}

pub(super) fn issue_from_current_records(
    owner: &ProjectionAdmissionOwner,
    parent: &ProjectionParentPreparation,
    source_review: &QualifiedProjectionSourceReview,
    compiler_review: &QualifiedProjectionCompilerReview,
    offer: &ParentOffer,
    child: &ChildCurrent,
    platform: &ProjectionConfinementObservation<'_>,
) -> Result<QualifiedProjectionAdmissionCheck, ProjectionAdmissionAuthorityError> {
    let witnesses = producer_witnesses(
        parent,
        source_review,
        compiler_review,
        offer,
        child,
        platform,
    )?;
    let support_definition = OperationLocalSupportDefinition::new(witnesses.iter().cloned())
        .map_err(|error| unavailable(error.to_string()))?;
    let evidence = support_definition
        .identity_evidence()
        .map_err(|error| unavailable(error.to_string()))?;
    support_definition
        .verify_identity_evidence(&evidence)
        .map_err(|error| unavailable(error.to_string()))?;

    let authority = owner.authority();
    let invocation = authority.invocation(&evidence, &support_definition)?;
    let binding = super::super::projection_spec()?.native_projection_binding()?;
    let (result, _) = execute_projection_check(&binding, &invocation, &evidence)?;
    let provenance = projection_provenance_id(&invocation, &support_definition)?;
    let producer = VerifiedProjectionProducerRecords {
        binding: invocation.binding().clone(),
        invocation: invocation.id().clone(),
        subject: invocation.subject().clone(),
        scope: invocation.scope().clone(),
        result,
        grade: EvidenceGrade::Reproducible,
        support: projection_support_id(&invocation, &support_definition)?,
        provenance,
        support_definition: support_definition.identity().clone(),
    };
    owner.mark_current(&invocation)?;
    owner.check_and_issue(invocation, &evidence, &support_definition, producer)
}

pub(super) fn parent_offer(
    parent: &ProjectionParentPreparation,
    source_review: &QualifiedProjectionSourceReview,
    compiler_review: &QualifiedProjectionCompilerReview,
    administrative_owner: KernelObjectIdentity,
    attempt: ContentId,
    platform: &ProjectionConfinementObservation<'_>,
) -> Result<ParentOffer, ProjectionAdmissionAuthorityError> {
    let administrative_owner_id = kernel_identity_id(administrative_owner)?;
    let challenge = canonical_id(
        "native-admission-challenge-v1",
        &[
            &attempt,
            &administrative_owner_id,
            platform.implementation(),
            platform.complete_build_inputs(),
            platform.build_receipt(),
            platform.runtime_closure(),
            parent.runs.identity(),
            parent.runs.execution_environment(),
            platform.native_confinement(),
            platform.generation(),
            platform.bound_policy(),
            parent.expected_capture(),
            platform.selected_policy_set(),
            source_review.receipt().id().content_id(),
            compiler_review.receipt().id().content_id(),
        ],
    )?;
    Ok(ParentOffer::new(
        administrative_owner,
        attempt,
        challenge,
        platform.implementation().clone(),
        platform.complete_build_inputs().clone(),
        parent.expected_capture.clone(),
        platform.selected_policies().clone(),
    )?)
}

pub(super) fn production_attempt_id(
    parent: &ProjectionParentPreparation,
    source_review: &QualifiedProjectionSourceReview,
    compiler_review: &QualifiedProjectionCompilerReview,
    administrative_owner: KernelObjectIdentity,
    platform: &ProjectionConfinementObservation<'_>,
) -> Result<ContentId, ProjectionAdmissionAuthorityError> {
    canonical_id(
        "native-admission-attempt-v1",
        &[
            platform.generation(),
            platform.native_confinement(),
            &kernel_identity_id(administrative_owner)?,
            platform.implementation(),
            platform.complete_build_inputs(),
            platform.build_receipt(),
            platform.runtime_closure(),
            parent.runs.identity(),
            parent.runs.execution_environment(),
            source_review.receipt().id().content_id(),
            compiler_review.receipt().id().content_id(),
        ],
    )
}

pub(super) fn production_d_generation(
    attempt: &ContentId,
    parent: &ProjectionParentPreparation,
    source_review: &QualifiedProjectionSourceReview,
    compiler_review: &QualifiedProjectionCompilerReview,
    platform: &ProjectionConfinementObservation<'_>,
    child_current: &ContentId,
) -> Result<ContentId, ProjectionAdmissionAuthorityError> {
    canonical_id(
        "native-admission-owner-generation-v1",
        &[
            attempt,
            platform.generation(),
            platform.implementation(),
            platform.complete_build_inputs(),
            platform.build_receipt(),
            platform.runtime_closure(),
            parent.runs.identity(),
            parent.runs.execution_environment(),
            platform.native_confinement(),
            platform.bound_policy(),
            platform.selected_policy_set(),
            source_review.receipt().id().content_id(),
            compiler_review.receipt().id().content_id(),
            child_current,
        ],
    )
}

fn producer_witnesses(
    parent: &ProjectionParentPreparation,
    source_review: &QualifiedProjectionSourceReview,
    compiler_review: &QualifiedProjectionCompilerReview,
    offer: &ParentOffer,
    child: &ChildCurrent,
    platform: &ProjectionConfinementObservation<'_>,
) -> Result<Vec<(String, ContentId)>, ProjectionAdmissionAuthorityError> {
    let source_receipt = source_review.receipt().id().content_id();
    let source_subject = source_review.subject().content_id();
    let compiler_receipt = compiler_review.receipt().id().content_id();
    let compiler_subject = compiler_review.subject().content_id();
    let qualification_policy = super::super::projection_admission_policy_id()?;
    let compiler_report = compiler_review.classification();
    let facts = [
        (
            "boundary.kernel-unchanged",
            canonical_id(
                "reviewed-kernel-closure-v2",
                &[
                    source_receipt,
                    source_subject,
                    compiler_receipt,
                    compiler_subject,
                    compiler_report,
                ],
            )?,
        ),
        (
            "boundary.projection-registry-open",
            canonical_id(
                "observed-open-registry-v2",
                &[child.capture(), child.composition()],
            )?,
        ),
        (
            "boundary.config-shape-checked",
            canonical_id(
                "observed-configuration-shape-v2",
                &[child.configuration_shape(), child.composition()],
            )?,
        ),
        (
            "boundary.inputs-immutable-and-selected",
            canonical_id(
                "reviewed-selected-inputs-v2",
                &[
                    source_receipt,
                    compiler_receipt,
                    platform.complete_build_inputs(),
                    platform.build_receipt(),
                    compiler_review.final_unit(),
                ],
            )?,
        ),
        (
            "boundary.mediated-reads-exact",
            canonical_id(
                "reviewed-mediated-reads-v2",
                &[
                    source_receipt,
                    compiler_receipt,
                    compiler_report,
                    parent.runs.execution_environment(),
                    platform.native_confinement(),
                    platform.generation(),
                    platform.bound_policy(),
                ],
            )?,
        ),
        (
            "boundary.semantic-envelope-separated",
            canonical_id(
                "reviewed-semantic-envelope-v2",
                &[
                    source_receipt,
                    compiler_receipt,
                    child.configuration_shape(),
                    compiler_report,
                ],
            )?,
        ),
        (
            "boundary.qualification-separate-from-confinement",
            canonical_id(
                "separate-qualification-confinement-v2",
                &[
                    qualification_policy.content_id(),
                    platform.selected_policy_set(),
                    platform.bound_policy(),
                    offer.challenge(),
                ],
            )?,
        ),
        (
            "boundary.native-source-and-dependencies-reviewed",
            canonical_id(
                "native-source-review-v2",
                &[
                    source_receipt,
                    source_review.build_receipt(),
                    source_subject,
                    compiler_receipt,
                    compiler_subject,
                    compiler_review.build_receipt(),
                    compiler_report,
                ],
            )?,
        ),
        (
            "boundary.native-loaded-code-identity-exact",
            canonical_id(
                "native-loaded-code-v2",
                &[
                    platform.implementation(),
                    compiler_review.artifact(),
                    compiler_review.final_unit(),
                    compiler_report,
                    platform.runtime_closure(),
                    parent.runs.identity(),
                ],
            )?,
        ),
        (
            "boundary.baseline-provider-kinds-complete",
            canonical_id(
                "observed-baseline-provider-set-v2",
                &[
                    child.baseline(),
                    &ordered_native_id("providers", child.providers())?,
                ],
            )?,
        ),
        (
            "boundary.federated-owner-closure-sealed",
            canonical_id(
                "observed-federated-owner-closure-v2",
                &[
                    child.closure(),
                    &ordered_native_id("graphs", child.graphs())?,
                    child.composition(),
                    source_receipt,
                ],
            )?,
        ),
    ];
    let mut witnesses = facts
        .into_iter()
        .map(|(name, support)| (name.to_owned(), support))
        .collect::<Vec<_>>();
    witnesses.extend(
        parent
            .runs
            .witnesses()
            .iter()
            .map(|witness| (witness.name().to_owned(), witness.support().clone())),
    );
    witnesses.sort_by(|left, right| left.0.cmp(&right.0));
    if witnesses.len() != 22 || witnesses.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return Err(unavailable(
            "production projection owner did not derive the exact 22-fact support set",
        ));
    }
    Ok(witnesses)
}

pub(super) fn receive_parent_until(
    exchange: &impl ParentProtocolExchange,
    deadline: Instant,
) -> Result<NativeDescriptorMessage, ProjectionAdmissionAuthorityError> {
    loop {
        if Instant::now() >= deadline {
            return Err(unavailable("projection child-current deadline expired"));
        }
        match exchange.receive().map_err(native_unavailable)? {
            Some(message) => return Ok(message),
            None => thread::sleep(POLL_INTERVAL),
        }
    }
}

pub(super) fn receive_parent_begin_until(
    exchange: &impl ParentProtocolExchange,
    deadline: Instant,
) -> Result<ParentBegin, ProjectionAdmissionAuthorityError> {
    loop {
        if Instant::now() >= deadline {
            return Err(unavailable("projection operation begin deadline expired"));
        }
        match exchange.receive() {
            Ok(Some(message)) => return Ok(ParentBegin::Message(message)),
            Ok(None) => thread::sleep(POLL_INTERVAL),
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
                return Ok(ParentBegin::PeerClosed);
            }
            Err(error) => return Err(native_unavailable(error)),
        }
    }
}

pub(super) fn receive_parent_bound_until(
    exchange: &impl ParentProtocolExchange,
    expected: &ServerFrame,
    deadline: Instant,
) -> Result<(), ProjectionAdmissionAuthorityError> {
    receive_parent_until(exchange, deadline)?
        .bind_frame(expected, 0)
        .map(|_| ())
        .map_err(native_unavailable)
}

pub(super) fn canonical_id(
    tag: &str,
    ids: &[&ContentId],
) -> Result<ContentId, ProjectionAdmissionAuthorityError> {
    canonical_content_id(tag, ids).map_err(|error| unavailable(error.to_string()))
}

pub(super) fn native_unavailable(
    error: impl std::fmt::Display,
) -> ProjectionAdmissionAuthorityError {
    unavailable(error.to_string())
}
