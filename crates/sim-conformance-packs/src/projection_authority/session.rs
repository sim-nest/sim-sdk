// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

impl ProjectionParentPreparation {
    /// Takes custody of the real parent-side producer owners.
    ///
    /// # Errors
    ///
    /// Refuses stale A/B custody, empty or mismatched policy selection,
    /// substituted confinement, or a hostile corpus for other program bytes.
    /// Success is a retained preparation, never D or qualification.
    pub fn prepare(
        image: Arc<ExecutingProjectionImage>,
        expected_capture: ContentId,
        confinement: ProjectionConfinementOwner,
        runs: Arc<VerifiedProjectionBoundaryRuns>,
        policies: BTreeSet<ContentId>,
    ) -> Result<Self, ProjectionAdmissionAuthorityError> {
        if policies.is_empty() {
            return Err(unavailable("projection policy selection is empty"));
        }
        image
            .reobserve_current()
            .map_err(|error| unavailable(error.to_string()))?;
        let review_subject = image
            .build_review_input()
            .with_current(|review| review.readable_input_closure().content_id())
            .map_err(|error| unavailable(error.to_string()))?
            .map_err(|error| unavailable(error.to_string()))?;
        if runs.native_program() != image.implementation() {
            return Err(unavailable(
                "hostile-run corpus did not execute the selected projection image",
            ));
        }
        if !confinement.matches_policies(&policies) {
            return Err(unavailable(
                "projection confinement does not retain the selected policy objects",
            ));
        }
        let confinement_id = confinement
            .lease()
            .map_err(|error| unavailable(error.to_string()))?
            .policy_set()
            .clone();
        confinement
            .while_current_image(&image, || ())
            .map_err(|error| unavailable(error.to_string()))?;
        let preparation = Self {
            source_review: ProjectionSourceReviewPrerequisite {
                build_receipt: image.build_receipt().clone(),
                input_closure: image.complete_input_closure().clone(),
                review_subject,
            },
            image,
            expected_capture,
            confinement,
            runs,
            policies,
            confinement_policy: confinement_id,
            reviews_issued: false,
        };
        preparation.while_current(|| ())?;
        Ok(preparation)
    }

    /// Returns A's opaque owner-bound source and toolchain review input.
    #[must_use]
    pub fn build_review_input(&self) -> &ProjectionBuildReviewInput {
        self.image.build_review_input()
    }

    /// Issues source and compiler-review support under this exact held build and platform.
    ///
    /// The caller supplies no generation identity. The SDK derives it inside
    /// the real platform observation from A/B, confinement, policy, and hostile
    /// run owners, then reviews the retained build before releasing the guard.
    /// Success returns the sole strong owner and receipt in one non-cloneable
    /// session; a descriptive identity can never recreate it.
    pub fn issue_reviews(
        &mut self,
    ) -> Result<ProjectionParentReviewSession, ProjectionAdmissionAuthorityError> {
        if self.reviews_issued {
            return Err(ProjectionAdmissionAuthorityError::ParentReviewAlreadyIssued);
        }
        let session = self.while_platform_current(|platform| {
            let source_owner =
                ProjectionSourceReviewOwner::boot(source_review_generation(self, &platform)?)?;
            let source_authority = source_owner.authority();
            let source = source_owner.review_and_issue(self.build_review_input())?;
            source.while_current_for_build(&source_authority, self.build_review_input(), || ())?;

            let compiler_owner =
                ProjectionCompilerReviewOwner::boot(compiler_review_generation(self, &platform)?)?;
            let compiler_authority = compiler_owner.authority();
            let compiler = compiler_owner.review_and_issue(self.build_review_input(), &platform)?;
            compiler.verify_current(&compiler_authority, &platform)?;

            Ok::<_, ProjectionAdmissionAuthorityError>(ProjectionParentReviewSession {
                source_owner,
                source_authority,
                source,
                compiler_owner,
                compiler_authority,
                compiler,
                terminal_binding: self.terminal_binding().clone(),
                phase: ProjectionParentReviewSessionPhase::Active,
            })
        })??;
        self.reviews_issued = true;
        Ok(session)
    }

    /// Returns the exact descriptive source-review request.
    #[must_use]
    pub const fn source_review_prerequisite(&self) -> &ProjectionSourceReviewPrerequisite {
        &self.source_review
    }

    /// Runs an action while every real parent owner remains current.
    pub fn while_current<T>(
        &self,
        action: impl FnOnce() -> T,
    ) -> Result<T, ProjectionAdmissionAuthorityError> {
        self.while_platform_current(|_| action())
    }

    pub(super) fn while_platform_current<T>(
        &self,
        action: impl FnOnce(ProjectionConfinementObservation<'_>) -> T,
    ) -> Result<T, ProjectionAdmissionAuthorityError> {
        self.require_parent_selection_current()?;
        let output = self
            .runs
            .while_current_observation(self.runs.execution_environment(), |platform| {
                if platform.implementation() != self.image.implementation()
                    || platform.complete_build_inputs() != self.image.complete_input_closure()
                    || platform.build_receipt() != self.image.build_receipt()
                    || platform.runtime_closure() != self.image.runtime_closure()
                    || platform.selected_policies() != &self.policies
                    || platform.bound_policy() != &self.confinement_policy
                    || platform.terminal_binding() != self.terminal_binding()
                {
                    return Err(unavailable(
                        "platform confinement observation differs from retained projection owners",
                    ));
                }
                Ok(action(platform))
            })
            .map_err(|error| unavailable(error.to_string()))??;
        self.require_parent_selection_current()?;
        Ok(output)
    }

    pub(super) fn require_parent_selection_current(
        &self,
    ) -> Result<(), ProjectionAdmissionAuthorityError> {
        if self.runs.native_program() != self.image.implementation()
            || !self.confinement.matches_policies(&self.policies)
            || self.image.build_receipt() != &self.source_review.build_receipt
            || self.image.complete_input_closure() != &self.source_review.input_closure
        {
            return Err(unavailable("projection parent owner selection changed"));
        }
        let lease = self
            .confinement
            .lease()
            .map_err(|error| unavailable(error.to_string()))?;
        if lease.policy_set() != &self.confinement_policy {
            return Err(unavailable("projection confinement generation changed"));
        }
        let review_subject = self
            .image
            .build_review_input()
            .with_current(|review| review.readable_input_closure().content_id())
            .map_err(|error| unavailable(error.to_string()))?
            .map_err(|error| unavailable(error.to_string()))?;
        if review_subject != self.source_review.review_subject {
            return Err(unavailable("projection source-review subject changed"));
        }
        Ok(())
    }

    /// Runs an action while both independent A reviews and every parent owner
    /// remain current.
    ///
    /// Equal build receipts or closure identities cannot substitute another
    /// retained build allocation: pointer-exact ownership is checked against
    /// the retained build owner before either review's evidence is trusted.
    ///
    /// Enters the retained build's currentness guard EXACTLY ONCE for the
    /// joined source/compiler review interval and shares the resulting borrow
    /// between both reviews (the platform/image observation this method also
    /// performs separately re-enters the same underlying mutex sequentially,
    /// not concurrently with this guard -- each acquisition completes before
    /// the next begins, so this does not self-deadlock; "exactly once" refers
    /// only to the joined-review interval, not the whole method). The two
    /// reviews' own
    /// [`QualifiedProjectionSourceReview::while_current`]/
    /// [`QualifiedProjectionCompilerReview::while_current`] each enter that
    /// same guard independently and must never be nested directly -- the
    /// guard wraps a non-reentrant lock, so nesting two acquisitions on the
    /// same thread deadlocks. This method exists specifically so admission can
    /// join both reviews without ever doing that.
    pub fn while_parent_reviews_current<T>(
        &self,
        source: &QualifiedProjectionSourceReview,
        source_authority: &ProjectionSourceReviewAuthority,
        compiler: &QualifiedProjectionCompilerReview,
        compiler_authority: &ProjectionCompilerReviewAuthority,
        action: impl FnOnce() -> T,
    ) -> Result<T, ProjectionAdmissionAuthorityError> {
        if !source.shares_build_owner(self.build_review_input()) {
            return Err(ProjectionSourceReviewError::Substituted("build owner").into());
        }
        if !compiler.shares_build_owner(self.build_review_input()) {
            return Err(ProjectionCompilerReviewError::Substituted("build owner").into());
        }
        let nested = self.while_platform_current(|platform| {
            self.build_review_input().with_current(|current| {
                source.while_current_with(source_authority, current, || {
                    compiler.while_current_with(compiler_authority, current, &platform, action)
                })
            })
        })?;
        let nested = nested.map_err(|error| unavailable(error.to_string()))?;
        nested.map_err(Into::into)?.map_err(Into::into)
    }

    /// Same single-build-lock discipline as [`Self::while_parent_reviews_current`]
    /// -- enters the retained build's currentness guard exactly once (via the
    /// outer `with_current`) and shares the borrow with both reviews through
    /// [`QualifiedProjectionSourceReview::while_current_with`]/
    /// [`QualifiedProjectionCompilerReview::while_current_with`], never nesting
    /// two independent acquisitions of that same non-reentrant guard.
    pub(crate) fn while_parent_reviews_exchange_then(
        &self,
        source: &QualifiedProjectionSourceReview,
        source_authority: &ProjectionSourceReviewAuthority,
        compiler: &QualifiedProjectionCompilerReview,
        compiler_authority: &ProjectionCompilerReviewAuthority,
        exchange: &UbuntuProjectionParentExchange,
        operation: impl FnOnce(
            &ProjectionConfinementObservation<'_>,
            &UbuntuProjectionGuardedExchange<'_>,
        ) -> Result<(), ProjectionAdmissionAuthorityError>,
        commit: impl FnOnce(
            &UbuntuProjectionGuardedExchange<'_>,
        ) -> Result<(), ProjectionAdmissionAuthorityError>,
    ) -> Result<(), ProjectionAdmissionAuthorityError> {
        self.require_parent_selection_current()?;
        if !source.shares_build_owner(self.build_review_input()) {
            return Err(ProjectionSourceReviewError::Substituted("build owner").into());
        }
        if !compiler.shares_build_owner(self.build_review_input()) {
            return Err(ProjectionCompilerReviewError::Substituted("build owner").into());
        }
        let mut operation = Some(operation);
        let mut commit = Some(commit);
        let mut operation_error = None;
        let mut commit_error = None;
        let nested = self
            .build_review_input()
            .with_current(|current| {
                source.while_current_with(source_authority, current, || {
                    self.runs.while_current_exchange_then_with(
                        self.runs.execution_environment(),
                        current,
                        exchange,
                        &mut |platform, guarded| {
                            let result = compiler.while_current_with(
                                compiler_authority,
                                current,
                                &platform,
                                || {
                                    operation.take().expect("parent operation runs once")(
                                        &platform, guarded,
                                    )
                                },
                            );
                            match result {
                                Ok(Ok(())) => Ok(()),
                                Ok(Err(error)) => {
                                    let message = error.to_string();
                                    operation_error = Some(error);
                                    Err(std::io::Error::other(message))
                                }
                                Err(error) => {
                                    let error = ProjectionAdmissionAuthorityError::from(error);
                                    let message = error.to_string();
                                    operation_error = Some(error);
                                    Err(std::io::Error::other(message))
                                }
                            }
                        },
                        &mut |guarded| match commit.take().expect("parent commit runs once")(
                            guarded,
                        ) {
                            Ok(()) => Ok(()),
                            Err(error) => {
                                let message = error.to_string();
                                commit_error = Some(error);
                                Err(std::io::Error::other(message))
                            }
                        },
                    )
                })
            })
            .map_err(|error| unavailable(error.to_string()))?
            .map_err(|error| unavailable(error.to_string()))?;
        if let Some(error) = operation_error.or(commit_error) {
            return Err(error);
        }
        nested.map_err(|error| unavailable(error.to_string()))?;
        self.require_parent_selection_current()
    }

    /// Returns the descriptive child-capture selection for an authenticated offer.
    ///
    /// This value is routing data, not actual C and not qualification evidence.
    #[must_use]
    pub const fn expected_capture(&self) -> &ContentId {
        &self.expected_capture
    }

    /// Returns the policy selection for an authenticated offer.
    ///
    /// The child must compare this set with its visited policy objects.
    #[must_use]
    pub fn policies(&self) -> &BTreeSet<ContentId> {
        &self.policies
    }

    /// Exact platform-issued execution/confinement generation later reissued
    /// only by terminal observation of this same native operation.
    #[must_use]
    pub fn terminal_binding(&self) -> &ContentId {
        self.confinement.terminal_binding()
    }
}

impl ProjectionParentReviewSession {
    /// Returns the current one-shot lifecycle phase.
    #[must_use]
    pub const fn phase(&self) -> ProjectionParentReviewSessionPhase {
        self.phase
    }

    /// Exact platform-issued execution/confinement binding retained here.
    ///
    /// This is correlation data for
    /// [`sim_platform_ubuntu_pc::UbuntuProjectionAdmissionCustody::execution_binding`];
    /// only the nonconstructible terminal observation authorizes reconciliation.
    #[must_use]
    pub const fn execution_binding(&self) -> &ContentId {
        &self.terminal_binding
    }

    /// Borrows the exact inputs accepted by a native-admission attempt.
    ///
    /// This performs a fresh pointer-exact build-owner join and full currentness
    /// check before lending either input. The native attempt independently
    /// repeats its guarded production join when it consumes them.
    pub fn admission_inputs<'a>(
        &'a self,
        parent: &ProjectionParentPreparation,
    ) -> Result<ProjectionParentReviewInputs<'a>, ProjectionAdmissionAuthorityError> {
        self.require_active()?;
        parent.while_parent_reviews_current(
            &self.source,
            &self.source_authority,
            &self.compiler,
            &self.compiler_authority,
            || (),
        )?;
        Ok(ProjectionParentReviewInputs {
            source: &self.source,
            source_authority: &self.source_authority,
            compiler: &self.compiler,
            compiler_authority: &self.compiler_authority,
        })
    }

    /// Revokes this exact review invocation after platform terminal proof.
    ///
    /// The terminal token is nonconstructible outside the Ubuntu platform and
    /// is supplied only by its custody callback after the original process and
    /// finite resource domain are observed terminal. A foreign parent is
    /// refused by allocation identity, not by equal hashes. State changes only
    /// after revocation succeeds, so any error retains the strongest still-owned
    /// review and permits an evidence-preserving retry.
    pub fn reconcile_terminal(
        &mut self,
        parent: &ProjectionParentPreparation,
        terminal: &ProjectionTerminalObservation,
    ) -> Result<(), ProjectionAdmissionAuthorityError> {
        if !self.source.shares_build_owner(parent.build_review_input()) {
            return Err(ProjectionSourceReviewError::Substituted("build owner").into());
        }
        if !self
            .compiler
            .shares_build_owner(parent.build_review_input())
        {
            return Err(ProjectionCompilerReviewError::Substituted("build owner").into());
        }
        if parent.terminal_binding() != &self.terminal_binding
            || terminal.execution_binding() != &self.terminal_binding
        {
            return Err(unavailable(
                "projection terminal observation belongs to another execution",
            ));
        }
        if self.phase == ProjectionParentReviewSessionPhase::Reconciled {
            return Ok(());
        }
        complete_parent_review_reconciliation(
            &mut self.phase,
            || self.source_owner.revoke(&self.source),
            || self.compiler_owner.revoke(&self.compiler),
        )
    }

    fn require_active(&self) -> Result<(), ProjectionAdmissionAuthorityError> {
        require_active_source_review_phase(self.phase)
    }
}

pub(super) fn require_active_source_review_phase(
    phase: ProjectionParentReviewSessionPhase,
) -> Result<(), ProjectionAdmissionAuthorityError> {
    if phase == ProjectionParentReviewSessionPhase::Active {
        Ok(())
    } else {
        Err(ProjectionAdmissionAuthorityError::ParentReviewReconciled)
    }
}

pub(super) fn complete_parent_review_reconciliation(
    phase: &mut ProjectionParentReviewSessionPhase,
    revoke_source: impl FnOnce() -> Result<(), ProjectionSourceReviewError>,
    revoke_compiler: impl FnOnce() -> Result<(), ProjectionCompilerReviewError>,
) -> Result<(), ProjectionAdmissionAuthorityError> {
    if *phase == ProjectionParentReviewSessionPhase::Active {
        revoke_source()?;
        *phase = ProjectionParentReviewSessionPhase::SourceRevoked;
    }
    if *phase == ProjectionParentReviewSessionPhase::SourceRevoked {
        revoke_compiler()?;
        *phase = ProjectionParentReviewSessionPhase::Reconciled;
    }
    Ok(())
}

fn source_review_generation(
    parent: &ProjectionParentPreparation,
    platform: &ProjectionConfinementObservation<'_>,
) -> Result<ContentId, ProjectionAdmissionAuthorityError> {
    Datum::Node {
        tag: Symbol::qualified("projection", "source-review-owner-generation-v1"),
        fields: vec![
            (
                Symbol::new("review-subject"),
                content_id_datum(&parent.source_review.review_subject),
            ),
            (
                Symbol::new("implementation"),
                content_id_datum(platform.implementation()),
            ),
            (
                Symbol::new("complete-build-inputs"),
                content_id_datum(platform.complete_build_inputs()),
            ),
            (
                Symbol::new("build-receipt"),
                content_id_datum(platform.build_receipt()),
            ),
            (
                Symbol::new("runtime-closure"),
                content_id_datum(platform.runtime_closure()),
            ),
            (
                Symbol::new("native-confinement"),
                content_id_datum(platform.native_confinement()),
            ),
            (
                Symbol::new("confinement-generation"),
                content_id_datum(platform.generation()),
            ),
            (
                Symbol::new("selected-policy-set"),
                content_id_datum(platform.selected_policy_set()),
            ),
            (
                Symbol::new("bound-policy"),
                content_id_datum(platform.bound_policy()),
            ),
            (
                Symbol::new("boundary-runs"),
                content_id_datum(parent.runs.identity()),
            ),
            (
                Symbol::new("terminal-binding"),
                content_id_datum(platform.terminal_binding()),
            ),
        ],
    }
    .content_id()
    .map_err(|error| unavailable(error.to_string()))
}

fn compiler_review_generation(
    parent: &ProjectionParentPreparation,
    platform: &ProjectionConfinementObservation<'_>,
) -> Result<ContentId, ProjectionAdmissionAuthorityError> {
    Datum::Node {
        tag: Symbol::qualified("projection", "compiler-review-owner-generation-v1"),
        fields: vec![
            (
                Symbol::new("review-subject"),
                content_id_datum(&parent.source_review.review_subject),
            ),
            (
                Symbol::new("implementation"),
                content_id_datum(platform.implementation()),
            ),
            (
                Symbol::new("complete-build-inputs"),
                content_id_datum(platform.complete_build_inputs()),
            ),
            (
                Symbol::new("build-receipt"),
                content_id_datum(platform.build_receipt()),
            ),
            (
                Symbol::new("runtime-closure"),
                content_id_datum(platform.runtime_closure()),
            ),
            (
                Symbol::new("native-confinement"),
                content_id_datum(platform.native_confinement()),
            ),
            (
                Symbol::new("confinement-generation"),
                content_id_datum(platform.generation()),
            ),
            (
                Symbol::new("selected-policy-set"),
                content_id_datum(platform.selected_policy_set()),
            ),
            (
                Symbol::new("bound-policy"),
                content_id_datum(platform.bound_policy()),
            ),
            (
                Symbol::new("boundary-runs"),
                content_id_datum(parent.runs.identity()),
            ),
            (
                Symbol::new("terminal-binding"),
                content_id_datum(platform.terminal_binding()),
            ),
        ],
    }
    .content_id()
    .map_err(|error| unavailable(error.to_string()))
}
