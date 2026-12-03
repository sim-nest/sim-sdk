// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

impl ParentOffer {
    /// Creates a descriptive offer from values already obtained under parent custody.
    pub fn new(
        administrative_owner: KernelObjectIdentity,
        attempt: ContentId,
        challenge: ContentId,
        implementation: ContentId,
        complete_input_closure: ContentId,
        expected_capture: ContentId,
        policies: BTreeSet<ContentId>,
    ) -> Result<Self, ProjectionAdmissionProtocolError> {
        require_nonempty_set(&policies, "projection admission policy set is empty")?;
        Ok(Self {
            administrative_owner,
            attempt,
            challenge,
            implementation,
            complete_input_closure,
            expected_capture,
            policies,
        })
    }

    /// Decodes and descriptor-binds the canonical message 6.
    pub fn from_message(
        message: NativeDescriptorMessage,
    ) -> Result<Self, ProjectionAdmissionProtocolError> {
        let frame = strict_frame(&message, FrameKind::Response, "native-offer", 6, Some(5))?;
        let value = frame_datum(&frame)?;
        let fields = node(&value, "native-offer-v5", 7)?;
        let offer = Self::new(
            kernel_identity(field(fields, "administrative-owner")?)?,
            content_id(field(fields, "attempt")?)?,
            content_id(field(fields, "challenge")?)?,
            content_id(field(fields, "implementation")?)?,
            content_id(field(fields, "complete-input-closure")?)?,
            content_id(field(fields, "expected-capture")?)?,
            policy_set(field(fields, "policies")?)?,
        )?;
        message.bind_frame(&offer.frame()?, 0).map_err(protocol)?;
        Ok(offer)
    }

    /// Encodes the one canonical message-6 frame.
    pub fn frame(&self) -> Result<ServerFrame, ProjectionAdmissionProtocolError> {
        response_frame("native-offer", 6, Some(5), self.datum())
    }

    fn datum(&self) -> Datum {
        projection_node(
            "native-offer-v5",
            vec![
                (
                    "administrative-owner",
                    kernel_identity_datum(self.administrative_owner),
                ),
                ("attempt", content_id_datum(&self.attempt)),
                ("challenge", content_id_datum(&self.challenge)),
                ("implementation", content_id_datum(&self.implementation)),
                (
                    "complete-input-closure",
                    content_id_datum(&self.complete_input_closure),
                ),
                ("expected-capture", content_id_datum(&self.expected_capture)),
                ("policies", ids_datum(&self.policies)),
            ],
        )
    }

    /// Parent kernel-object identity bound to the authenticated channel.
    #[must_use]
    pub const fn administrative_owner(&self) -> KernelObjectIdentity {
        self.administrative_owner
    }

    /// Owner-derived one-shot attempt identity.
    #[must_use]
    pub const fn attempt(&self) -> &ContentId {
        &self.attempt
    }

    /// Challenge binding the exact producer and platform observations.
    #[must_use]
    pub const fn challenge(&self) -> &ContentId {
        &self.challenge
    }

    /// Exact executing implementation identity.
    #[must_use]
    pub const fn implementation(&self) -> &ContentId {
        &self.implementation
    }

    /// Exact complete consumed input closure.
    #[must_use]
    pub const fn complete_input_closure(&self) -> &ContentId {
        &self.complete_input_closure
    }

    /// Expected retained factory capture.
    #[must_use]
    pub const fn expected_capture(&self) -> &ContentId {
        &self.expected_capture
    }

    /// Exact selected policy-owner set.
    #[must_use]
    pub const fn policies(&self) -> &BTreeSet<ContentId> {
        &self.policies
    }
}

impl ChildCurrent {
    pub(super) fn from_observation<F: ProjectionFactoryCapture>(
        offer: &ParentOffer,
        child: &ProjectionChildFactoryObservation<F>,
    ) -> Result<Self, ProjectionAdmissionProtocolError> {
        let current = Self {
            attempt: offer.attempt.clone(),
            challenge: offer.challenge.clone(),
            implementation: offer.implementation.clone(),
            complete_input_closure: offer.complete_input_closure.clone(),
            capture: child.factory.projection_capture().clone(),
            policies: child.policies.clone(),
            composition: child.composition.identity.clone(),
            configuration_shape: child.composition.configuration_shape.clone(),
            providers: child.composition.providers.clone(),
            baseline: child.composition.baseline.clone(),
            graphs: child.composition.graphs.clone(),
            closure: child.composition.closure.clone(),
        };
        current.verify_composition()?;
        Ok(current)
    }

    /// Decodes, binds, and internally verifies canonical message 7.
    pub fn from_message(
        message: NativeDescriptorMessage,
    ) -> Result<Self, ProjectionAdmissionProtocolError> {
        let frame = strict_frame(&message, FrameKind::Response, "child-current", 7, Some(6))?;
        let value = frame_datum(&frame)?;
        let fields = node(&value, "child-current-v4", 12)?;
        let current = Self {
            attempt: content_id(field(fields, "attempt")?)?,
            challenge: content_id(field(fields, "challenge")?)?,
            implementation: content_id(field(fields, "implementation")?)?,
            complete_input_closure: content_id(field(fields, "complete-input-closure")?)?,
            capture: content_id(field(fields, "capture")?)?,
            policies: policy_set(field(fields, "policies")?)?,
            composition: content_id(field(fields, "composition")?)?,
            configuration_shape: content_id(field(fields, "configuration-shape")?)?,
            providers: ordered_ids(field(fields, "providers")?)?,
            baseline: content_id(field(fields, "baseline")?)?,
            graphs: ordered_ids(field(fields, "graphs")?)?,
            closure: content_id(field(fields, "closure")?)?,
        };
        current.verify_composition()?;
        message.bind_frame(&current.frame()?, 0).map_err(protocol)?;
        Ok(current)
    }

    /// Encodes the one canonical message-7 frame.
    pub fn frame(&self) -> Result<ServerFrame, ProjectionAdmissionProtocolError> {
        response_frame("child-current", 7, Some(6), self.datum())
    }

    /// Canonical identity of the complete message-7 subject.
    pub fn identity(&self) -> Result<ContentId, ProjectionAdmissionProtocolError> {
        self.datum().content_id().map_err(protocol)
    }

    /// Re-derives and checks the aggregate child composition identity.
    pub fn verify_composition(&self) -> Result<(), ProjectionAdmissionProtocolError> {
        if self.composition != child_composition_id(self)? {
            return Err(ProjectionAdmissionProtocolError::new(
                "projection child composition statement is internally inconsistent",
            ));
        }
        Ok(())
    }

    fn datum(&self) -> Datum {
        projection_node(
            "child-current-v4",
            vec![
                ("attempt", content_id_datum(&self.attempt)),
                ("challenge", content_id_datum(&self.challenge)),
                ("implementation", content_id_datum(&self.implementation)),
                (
                    "complete-input-closure",
                    content_id_datum(&self.complete_input_closure),
                ),
                ("capture", content_id_datum(&self.capture)),
                ("policies", ids_datum(&self.policies)),
                ("composition", content_id_datum(&self.composition)),
                (
                    "configuration-shape",
                    content_id_datum(&self.configuration_shape),
                ),
                ("providers", ordered_ids_datum(&self.providers)),
                ("baseline", content_id_datum(&self.baseline)),
                ("graphs", ordered_ids_datum(&self.graphs)),
                ("closure", content_id_datum(&self.closure)),
            ],
        )
    }

    /// Attempt identity repeated from message 6.
    #[must_use]
    pub const fn attempt(&self) -> &ContentId {
        &self.attempt
    }
    /// Challenge repeated from message 6.
    #[must_use]
    pub const fn challenge(&self) -> &ContentId {
        &self.challenge
    }
    /// Exact implementation repeated from message 6.
    #[must_use]
    pub const fn implementation(&self) -> &ContentId {
        &self.implementation
    }
    /// Complete input closure repeated from message 6.
    #[must_use]
    pub const fn complete_input_closure(&self) -> &ContentId {
        &self.complete_input_closure
    }
    /// Actual retained factory capture.
    #[must_use]
    pub const fn capture(&self) -> &ContentId {
        &self.capture
    }
    /// Actual selected policy-owner set.
    #[must_use]
    pub const fn policies(&self) -> &BTreeSet<ContentId> {
        &self.policies
    }
    /// Actual complete child composition identity.
    #[must_use]
    pub const fn composition(&self) -> &ContentId {
        &self.composition
    }
    /// Checked configuration and Shape selection.
    #[must_use]
    pub const fn configuration_shape(&self) -> &ContentId {
        &self.configuration_shape
    }
    /// Ordered provider-owner identities.
    #[must_use]
    pub fn providers(&self) -> &[ContentId] {
        &self.providers
    }
    /// Baseline-membership owner identity.
    #[must_use]
    pub const fn baseline(&self) -> &ContentId {
        &self.baseline
    }
    /// Ordered graph-owner identities.
    #[must_use]
    pub fn graphs(&self) -> &[ContentId] {
        &self.graphs
    }
    /// Federated closure owner identity.
    #[must_use]
    pub const fn closure(&self) -> &ContentId {
        &self.closure
    }
}
