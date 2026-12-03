// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

impl<F: ProjectionFactoryCapture> ProjectionChildFactoryObservation<F> {
    /// Observes and retains the actual loaded child factory.
    pub fn observe(
        factory: F,
        policies: BTreeSet<ContentId>,
    ) -> Result<Self, ProjectionAdmissionProtocolError> {
        if policies.is_empty() {
            return Err(ProjectionAdmissionProtocolError::new(
                "projection child policy selection is empty",
            ));
        }
        let composition = observe_child_factory(&factory, &policies).map_err(protocol)?;
        Ok(Self {
            factory,
            policies,
            composition,
        })
    }

    pub(super) fn while_current<T>(
        &self,
        expected_capture: &ContentId,
        expected_policies: &BTreeSet<ContentId>,
        action: impl FnOnce() -> T,
    ) -> Result<T, ProjectionAdmissionProtocolError> {
        if self.factory.projection_capture() != expected_capture
            || &self.policies != expected_policies
        {
            return Err(ProjectionAdmissionProtocolError::new(
                "actual child factory differs from the parent boot selection",
            ));
        }
        let mut visitor = ConcreteProjectionVisitor::matching(&self.policies, &self.composition);
        self.factory
            .with_projection_evidence_current(&mut visitor, action)
            .map_err(protocol)
    }
}

impl ProjectionNativeAdmission {
    /// Owner-derived attempt identity.
    #[must_use]
    pub const fn attempt(&self) -> &ContentId {
        &self.attempt
    }
    /// Parent-issued D receipt identity.
    #[must_use]
    pub const fn receipt(&self) -> &ContentId {
        &self.receipt
    }
    /// Exact handshake challenge.
    #[must_use]
    pub const fn challenge(&self) -> &ContentId {
        &self.challenge
    }
    /// Exact current-C statement identity.
    #[must_use]
    pub const fn child_current(&self) -> &ContentId {
        &self.child_current
    }
    /// Descriptive admitted implementation identity.
    #[must_use]
    pub const fn implementation(&self) -> &ContentId {
        &self.implementation
    }
    /// Descriptive admitted complete input closure.
    #[must_use]
    pub const fn complete_input_closure(&self) -> &ContentId {
        &self.complete_input_closure
    }
}

impl ProjectionNativeAdmissionOffer {
    fn receive_once<C: ProjectionAdmissionChannel>(
        channel: &C,
        deadline: Instant,
    ) -> Result<Self, ProjectionAdmissionProtocolError> {
        channel.revalidate()?;
        let offer = ParentOffer::from_message(receive_child_until(channel, deadline)?)?;
        if offer.administrative_owner != channel.creator_identity() {
            return Err(ProjectionAdmissionProtocolError::new(
                "projection admission offer came from a substituted administrative owner",
            ));
        }
        channel.revalidate()?;
        Ok(Self { offer })
    }

    /// Exact expected loaded-factory capture.
    #[must_use]
    pub const fn expected_capture(&self) -> &ContentId {
        &self.offer.expected_capture
    }
    /// Exact selected policy owners.
    #[must_use]
    pub const fn policies(&self) -> &BTreeSet<ContentId> {
        &self.offer.policies
    }
    /// Exact executing implementation.
    #[must_use]
    pub const fn implementation(&self) -> &ContentId {
        &self.offer.implementation
    }
    /// Exact complete consumed input closure.
    #[must_use]
    pub const fn complete_input_closure(&self) -> &ContentId {
        &self.offer.complete_input_closure
    }
}

impl<C, F> ActivatedProjectionAdmissionSession<C, F>
where
    C: ProjectionAdmissionChannel,
    F: ProjectionFactoryCapture,
{
    /// Consumes actual C and the admission channel to complete messages 6-11.
    pub fn activate(
        child: ProjectionChildFactoryObservation<F>,
        channel: C,
        deadline: Instant,
    ) -> Result<Self, ProjectionAdmissionProtocolError> {
        let received = ProjectionNativeAdmissionOffer::receive_once(&channel, deadline)?;
        let offer = received.offer;
        if offer.administrative_owner != channel.creator_identity() {
            return Err(ProjectionAdmissionProtocolError::new(
                "projection admission channel owner changed after offer",
            ));
        }
        let admission = child.while_current(
            &offer.expected_capture,
            &offer.policies,
            || -> Result<ProjectionNativeAdmission, ProjectionAdmissionProtocolError> {
                channel.revalidate()?;
                let current = ChildCurrent::from_observation(&offer, &child)?;
                let child_current = current.identity()?;
                channel.send_frame(&current.frame()?)?;
                let admitted = Admitted::from_message(receive_child_until(&channel, deadline)?)?;
                if admitted.attempt != offer.attempt
                    || admitted.challenge != offer.challenge
                    || admitted.child_current != child_current
                    || admitted.implementation != offer.implementation
                    || admitted.complete_input_closure != offer.complete_input_closure
                {
                    return Err(ProjectionAdmissionProtocolError::new(
                        "projection admitted statement does not acknowledge current C",
                    ));
                }
                channel.revalidate()?;
                let acknowledgement = AdmissionAcknowledged::new(&admitted);
                let acknowledgement_id = acknowledgement.identity()?;
                let admission = ProjectionNativeAdmission {
                    attempt: admitted.attempt,
                    challenge: admitted.challenge,
                    child_current: admitted.child_current,
                    receipt: admitted.receipt,
                    implementation: admitted.implementation,
                    complete_input_closure: admitted.complete_input_closure,
                };
                channel.send_frame(&acknowledgement.frame()?)?;
                let activated = Activated::from_message(receive_child_until(&channel, deadline)?)?;
                if activated.attempt != admission.attempt
                    || activated.challenge != admission.challenge
                    || activated.child_current != admission.child_current
                    || activated.receipt != admission.receipt
                    || activated.acknowledgement != acknowledgement_id
                {
                    return Err(ProjectionAdmissionProtocolError::new(
                        "projection activation differs from acknowledged provisional D",
                    ));
                }
                channel.send_frame(&ActivationComplete::new(&activated)?.frame()?)?;
                channel.revalidate()?;
                Ok(admission)
            },
        )??;
        Ok(Self {
            channel,
            child,
            admission,
            expected_capture: offer.expected_capture,
            policies: offer.policies,
            next_sequence: 0,
            phase: ProjectionNativeAdmissionPhase::Serving,
        })
    }

    /// Exact admitted implementation.
    #[must_use]
    pub const fn implementation(&self) -> &ContentId {
        self.admission.implementation()
    }
    /// Exact admitted input closure.
    #[must_use]
    pub const fn complete_input_closure(&self) -> &ContentId {
        self.admission.complete_input_closure()
    }
    /// Actual retained C capture.
    #[must_use]
    pub const fn loaded_capture(&self) -> &ContentId {
        &self.expected_capture
    }
    /// Exact selected policy owners.
    #[must_use]
    pub const fn policies(&self) -> &BTreeSet<ContentId> {
        &self.policies
    }
    /// Parent-retained D receipt.
    #[must_use]
    pub const fn checker_receipt(&self) -> &ContentId {
        self.admission.receipt()
    }
    /// Owner-derived attempt identity.
    #[must_use]
    pub const fn attempt(&self) -> &ContentId {
        self.admission.attempt()
    }
    /// Current terminal-safe session phase.
    #[must_use]
    pub const fn phase(&self) -> ProjectionNativeAdmissionPhase {
        self.phase
    }

    /// Executes one World operation between exact grant and acceptance frames.
    pub fn with_world_operation<T>(
        &mut self,
        policy: &ContentId,
        deadline: Instant,
        action: impl FnOnce() -> T,
    ) -> Result<T, ProjectionAdmissionProtocolError> {
        if self.phase != ProjectionNativeAdmissionPhase::Serving {
            return Err(ProjectionAdmissionProtocolError::new(
                "projection child session is not serving",
            ));
        }
        if !self.policies.contains(policy) {
            self.phase = ProjectionNativeAdmissionPhase::Refused;
            return Err(ProjectionAdmissionProtocolError::new(
                "projection operation policy differs",
            ));
        }
        let statement = OperationStatement::new(
            self.admission.attempt.clone(),
            self.next_sequence,
            policy.clone(),
            self.admission.implementation.clone(),
            self.admission.complete_input_closure.clone(),
            self.admission.receipt.clone(),
        );
        if let Err(error) =
            self.channel
                .send_frame(&statement.frame(0, FrameKind::Request, "begin")?)
        {
            self.phase = ProjectionNativeAdmissionPhase::Uncertain;
            return Err(error);
        }
        let granted = statement.frame(1, FrameKind::Response, "granted")?;
        if let Err(error) = receive_child_bound_until(&self.channel, &granted, deadline) {
            self.phase = ProjectionNativeAdmissionPhase::Uncertain;
            return Err(error);
        }
        let output = self
            .child
            .while_current(&self.expected_capture, &self.policies, || {
                let output = action();
                self.channel
                    .send_frame(&statement.frame(2, FrameKind::Request, "finish")?)?;
                receive_child_bound_until(
                    &self.channel,
                    &statement.frame(3, FrameKind::Response, "accepted")?,
                    deadline,
                )?;
                self.channel.revalidate()?;
                Ok::<T, ProjectionAdmissionProtocolError>(output)
            });
        let output = match output {
            Ok(Ok(output)) => output,
            Ok(Err(error)) | Err(error) => {
                self.phase = ProjectionNativeAdmissionPhase::Uncertain;
                return Err(error);
            }
        };
        self.next_sequence = self.next_sequence.checked_add(1).ok_or_else(|| {
            ProjectionAdmissionProtocolError::new("projection operation sequence exhausted")
        })?;
        Ok(output)
    }
}

pub(super) struct ConcreteProjectionVisitor<'a> {
    expected_policies: &'a BTreeSet<ContentId>,
    expected_composition: Option<&'a ProjectionChildComposition>,
    configuration_shape: Option<ContentId>,
    providers: Vec<ContentId>,
    policies: BTreeSet<ContentId>,
    baseline: Option<ContentId>,
    graphs: Vec<ContentId>,
    closure: Option<ContentId>,
}

impl<'a> ConcreteProjectionVisitor<'a> {
    pub(super) fn new(expected_policies: &'a BTreeSet<ContentId>) -> Self {
        Self {
            expected_policies,
            expected_composition: None,
            configuration_shape: None,
            providers: Vec::new(),
            policies: BTreeSet::new(),
            baseline: None,
            graphs: Vec::new(),
            closure: None,
        }
    }

    fn matching(
        expected_policies: &'a BTreeSet<ContentId>,
        expected_composition: &'a ProjectionChildComposition,
    ) -> Self {
        let mut visitor = Self::new(expected_policies);
        visitor.expected_composition = Some(expected_composition);
        visitor
    }

    pub(super) fn snapshot(&self) -> Result<ProjectionChildComposition, CliError> {
        let configuration_shape = self
            .configuration_shape
            .as_ref()
            .ok_or_else(|| CliError::new("projection configuration Shape is absent"))?;
        let baseline = self
            .baseline
            .as_ref()
            .ok_or_else(|| CliError::new("projection baseline owner is absent"))?;
        let closure = self
            .closure
            .as_ref()
            .ok_or_else(|| CliError::new("projection federated closure is absent"))?;
        if self.providers.is_empty() {
            return Err(CliError::new("projection provider set is empty"));
        }
        if self.graphs.is_empty() {
            return Err(CliError::new("projection owner graph set is empty"));
        }
        if &self.policies != self.expected_policies {
            return Err(CliError::new(
                "loaded projection policy objects differ from the selected policy set",
            ));
        }
        let mut providers = self.providers.clone();
        providers.sort();
        let mut graphs = self.graphs.clone();
        graphs.sort();
        let identity = canonical_projection_id(
            "retained-factory-composition-v1",
            &[
                configuration_shape,
                &ordered_projection_id("provider-owners-v1", &providers)?,
                &ordered_projection_id(
                    "selected-policy-owners-v1",
                    &self.policies.iter().cloned().collect::<Vec<_>>(),
                )?,
                baseline,
                &ordered_projection_id("projection-graph-owners-v1", &graphs)?,
                closure,
            ],
        )?;
        Ok(ProjectionChildComposition {
            identity,
            configuration_shape: configuration_shape.clone(),
            providers,
            policies: self.policies.clone(),
            baseline: baseline.clone(),
            graphs,
            closure: closure.clone(),
        })
    }

    fn observe(owner: &dyn ProjectionOwnedEvidence) -> Result<ContentId, CliError> {
        owner.reobserve_current()?;
        let canonical = owner.canonical()?;
        owner.reobserve_current()?;
        canonical
            .content_id()
            .map_err(|error| CliError::new(error.to_string()))
    }
}

impl ProjectionFactoryEvidenceVisitor for ConcreteProjectionVisitor<'_> {
    fn configuration_shape(
        &mut self,
        configuration: &Datum,
        shape: &dyn ProjectionConfigurationShapeEvidence,
    ) -> Result<(), CliError> {
        if self.configuration_shape.is_some() {
            return Err(CliError::new(
                "projection configuration Shape is duplicated",
            ));
        }
        shape.reobserve_current()?;
        shape.verify_configuration(configuration)?;
        let shape_id = Self::observe(shape)?;
        shape.verify_configuration(configuration)?;
        shape.reobserve_current()?;
        self.configuration_shape = Some(canonical_projection_id(
            "configuration-shape-selection-v1",
            &[
                &configuration
                    .content_id()
                    .map_err(|error| CliError::new(error.to_string()))?,
                &shape_id,
            ],
        )?);
        Ok(())
    }

    fn provider_registration(
        &mut self,
        provider: &dyn ProjectionOwnedEvidence,
    ) -> Result<(), CliError> {
        let identity = Self::observe(provider)?;
        if self.providers.contains(&identity) {
            return Err(CliError::new("projection provider owner is duplicated"));
        }
        self.providers.push(identity);
        Ok(())
    }

    fn selected_policy(&mut self, policy: &dyn ProjectionOwnedEvidence) -> Result<(), CliError> {
        let identity = Self::observe(policy)?;
        if !self.policies.insert(identity) {
            return Err(CliError::new("projection policy owner is duplicated"));
        }
        Ok(())
    }

    fn baseline_membership(
        &mut self,
        membership: &dyn ProjectionOwnedEvidence,
    ) -> Result<(), CliError> {
        if self.baseline.replace(Self::observe(membership)?).is_some() {
            return Err(CliError::new("projection baseline owner is duplicated"));
        }
        Ok(())
    }

    fn graph_owner(&mut self, owner: &dyn ProjectionOwnedEvidence) -> Result<(), CliError> {
        let identity = Self::observe(owner)?;
        if self.graphs.contains(&identity) {
            return Err(CliError::new("projection graph owner is duplicated"));
        }
        self.graphs.push(identity);
        Ok(())
    }

    fn federated_closure(&mut self, closure: &dyn ProjectionOwnedEvidence) -> Result<(), CliError> {
        if self.closure.replace(Self::observe(closure)?).is_some() {
            return Err(CliError::new("projection federated closure is duplicated"));
        }
        Ok(())
    }

    fn complete(&mut self) -> Result<(), CliError> {
        let composition = self.snapshot()?;
        if self
            .expected_composition
            .is_some_and(|expected| expected != &composition)
        {
            return Err(CliError::new("actual child projection composition changed"));
        }
        Ok(())
    }
}

fn observe_child_factory<F: ProjectionFactoryCapture>(
    factory: &F,
    policies: &BTreeSet<ContentId>,
) -> Result<ProjectionChildComposition, CliError> {
    let mut visitor = ConcreteProjectionVisitor::new(policies);
    factory.visit_projection_evidence(&mut visitor)?;
    visitor.snapshot()
}
