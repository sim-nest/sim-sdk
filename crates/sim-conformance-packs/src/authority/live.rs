// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

impl OperationLocalOwner {
    /// Starts one provider-owned generation from its durable boot identity.
    pub fn boot(generation: ContentId) -> Self {
        Self {
            state: Arc::new(Mutex::new(OwnerState {
                generation,
                revision: 0,
                decisions: BTreeMap::new(),
            })),
        }
    }

    /// Issues a weak, operation-only handle for an admitted consumer.
    pub fn operation_handle(&self) -> OperationLocalAuthority {
        let generation = self
            .state
            .lock()
            .map(|state| state.generation.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().generation.clone());
        OperationLocalAuthority {
            state: Arc::downgrade(&self.state),
            generation,
        }
    }

    /// Selects `Current` for the exact subject and input closure `evidence`
    /// identifies. That pair is what `check_and_issue` binds a decision to.
    /// Input closure is not a function of the subject, so the subject alone
    /// does not name the recorded decision.
    pub fn mark_current(
        &self,
        evidence: &OperationLocalEvidence,
    ) -> Result<(), OperationLocalAuthorityError> {
        self.record(evidence, RevocationStatus::Current)
    }

    /// Selects `Revoked` for the exact subject and input closure `evidence`
    /// identifies.
    pub fn revoke(
        &self,
        evidence: &OperationLocalEvidence,
    ) -> Result<(), OperationLocalAuthorityError> {
        self.record(evidence, RevocationStatus::Revoked)
    }

    fn record(
        &self,
        evidence: &OperationLocalEvidence,
        status: RevocationStatus,
    ) -> Result<(), OperationLocalAuthorityError> {
        let key = operation_key(evidence)?;
        let mut state = lock_arc(&self.state)?;
        state.revision = state
            .revision
            .checked_add(1)
            .ok_or(OperationLocalAuthorityError::Unavailable)?;
        state.decisions.insert(key.id().clone(), (key, status));
        Ok(())
    }
}

impl OperationLocalAuthority {
    /// Returns the durable boot-generation identity bound to this handle.
    pub const fn generation(&self) -> &ContentId {
        &self.generation
    }

    /// Confirms that the exact provider generation which issued this handle is live.
    pub fn ensure_live(&self) -> Result<(), OperationLocalAuthorityError> {
        let strong = self
            .state
            .upgrade()
            .ok_or(OperationLocalAuthorityError::Unavailable)?;
        let state = lock_arc(&strong)?;
        if state.generation == self.generation {
            Ok(())
        } else {
            Err(OperationLocalAuthorityError::ForeignAuthority)
        }
    }

    /// Runs the checker and issues a Bootstrap-grade, live-bound exact-input artifact.
    pub fn check_and_issue(
        &self,
        binding: CheckerBinding,
        invocation: sim_conformance_core::CheckInvocation,
        evidence: &OperationLocalEvidence,
        support_definition: &OperationLocalSupportDefinition,
        provenance: EvidenceProvenanceId,
        support: EvidenceSetId,
    ) -> Result<QualifiedOperationLocalCheck, OperationLocalAuthorityError> {
        support_definition.verify_evidence(evidence)?;
        verify_operation_invocation(&binding, &invocation, evidence)?;
        let strong = self
            .state
            .upgrade()
            .ok_or(OperationLocalAuthorityError::Unavailable)?;
        let state = lock_arc(&strong)?;
        if state.generation != self.generation {
            return Err(OperationLocalAuthorityError::ForeignAuthority);
        }
        let set = snapshot(&state)?;
        let key = CheckerRevocationKey::for_invocation(owner_revocation_source()?, &invocation)?;
        let selection = set.lookup(&key);
        let binding_text = render(binding.id().content_id());
        let subject_text = render(invocation.subject().content_id());
        let request = PackRequest {
            checker: "checker/c-op",
            binding: &binding_text,
            subject: &subject_text,
            scope: "operation/local",
            evidence,
        };
        let (result, observations) = match packs::operation::check(&request) {
            PackVerdict::Pass {
                result,
                observations,
            } => (result, observations),
            PackVerdict::Refused(failure) => {
                return Err(OperationLocalAuthorityError::Refused(failure));
            }
            PackVerdict::UnimplementedPack { .. } => {
                return Err(OperationLocalAuthorityError::Unsupported);
            }
        };
        let receipt = CheckerReceipt::passing(
            &binding,
            &invocation,
            result,
            EvidenceGrade::Bootstrap,
            provenance,
            operation_local_policy_id()?,
            support,
            &selection,
        )?;
        let observation = selection.bind_receipt(receipt.id().clone());
        receipt.verify(&binding, &invocation, &observation)?;
        Ok(QualifiedOperationLocalCheck {
            authority: Arc::downgrade(&strong),
            generation: self.generation.clone(),
            binding,
            invocation,
            selection,
            receipt,
            observation,
            observations,
            support_definition: support_definition.identity().clone(),
        })
    }

    /// Resolves an artifact against the exact live boot owner.
    pub fn observe_receipt(
        &self,
        qualified: &QualifiedOperationLocalCheck,
    ) -> Result<CheckerRevocationObservation, OperationLocalAuthorityError> {
        if self.generation != qualified.generation
            || !Weak::ptr_eq(&self.state, &qualified.authority)
        {
            return Err(OperationLocalAuthorityError::ForeignAuthority);
        }
        let strong = self
            .state
            .upgrade()
            .ok_or(OperationLocalAuthorityError::Unavailable)?;
        let state = lock_arc(&strong)?;
        let set = snapshot(&state)?;
        Ok(set
            .lookup(qualified.selection.key())
            .bind_receipt(qualified.receipt.id().clone()))
    }
}

impl QualifiedOperationLocalCheck {
    /// Returns the exact installed checker binding.
    pub const fn binding(&self) -> &CheckerBinding {
        &self.binding
    }
    /// Returns the exact checker invocation.
    pub const fn invocation(&self) -> &sim_conformance_core::CheckInvocation {
        &self.invocation
    }
    /// Returns the issue-time owner selection.
    pub const fn issue_selection(&self) -> &CheckerRevocationSelection {
        &self.selection
    }
    /// Returns the exact checker receipt.
    pub const fn receipt(&self) -> &CheckerReceipt {
        &self.receipt
    }
    /// Returns the receipt-bound issue observation.
    pub const fn issue_observation(&self) -> &CheckerRevocationObservation {
        &self.observation
    }
    /// Returns deterministic observations covered by the result.
    pub fn observations(&self) -> &[CheckObservation] {
        &self.observations
    }

    /// Projects semantic receipt roles into non-promotable comparison values.
    pub fn comparison_identities(&self) -> OperationLocalComparisonIdentities {
        OperationLocalComparisonIdentities {
            binding: self.binding.id().content_id().clone(),
            checker_code: self.invocation.checker_code().content_id().clone(),
            pack: self.invocation.pack().content_id().clone(),
            subject: self.invocation.subject().content_id().clone(),
            scope: self.invocation.scope().content_id().clone(),
            input_closure: self.invocation.input_closure().content_id().clone(),
            execution: self.invocation.execution().id().content_id().clone(),
            invocation: self.invocation.id().content_id().clone(),
            result: self.receipt.result().content_id().clone(),
            grade: self.receipt.grade(),
            provenance: self.receipt.provenance().content_id().clone(),
            policy: self.receipt.policy().content_id().clone(),
            support: self.receipt.support().content_id().clone(),
            support_definition: self.support_definition.clone(),
        }
    }

    /// Verifies issue coherence and fresh live-owner currentness.
    pub fn verify_current(
        &self,
        authority: &OperationLocalAuthority,
    ) -> Result<CheckerRevocationObservation, OperationLocalAuthorityError> {
        if self.selection.bind_receipt(self.receipt.id().clone()) != self.observation {
            return Err(ConformanceError::InvocationMismatch("issue observation").into());
        }
        self.receipt
            .verify(&self.binding, &self.invocation, &self.observation)?;
        let current = authority.observe_receipt(self)?;
        self.receipt
            .verify(&self.binding, &self.invocation, &current)?;
        Ok(current)
    }
}
