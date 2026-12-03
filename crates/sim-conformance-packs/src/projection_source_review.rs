// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Owner-issued review of the exact retained inputs to a native projection build.
//!
//! This owner is deliberately narrower than projection admission. It reviews one
//! held build while [`ProjectionBuildReviewInput::with_current`] keeps the real
//! source, toolchain, output, and artifact custody live. A successful review is
//! an input to admission; it is never admission by itself.
//!
//! Rust inputs are parsed and checked against a deliberately closed AST policy.
//! Unsupported dispatch, expansion, or attributes fail closed; hashes establish
//! identity and current custody, never source semantics.

#[path = "projection_source_review/inputs.rs"]
mod inputs;
use inputs::*;
#[path = "projection_source_review/receipt.rs"]
mod receipt;
use receipt::*;

use std::collections::BTreeSet;
use std::fmt;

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
    ConsumedBuildInputOrigin, ConsumedBuildInputsPrerequisiteKind, CurrentConsumedBuildInput,
    CurrentProjectionBuildReview, NativeArtifactTarget, NativeBuildRequest,
    ProjectionBuildReviewInput,
};
use syn::visit::Visit;

use crate::owner_revocation_source;

const REVIEW_SCOPE: &str = "boundary/projection-native-source-review";
const REVIEW_POLICY: &str = "sim-sdk/projection-native-source-review-v2";
const REVIEW_CHECKER: &str = "checker/projection-native-source-review";
const REVIEW_PACK: &str = "pack/projection-native-source-review-v2";

/// One source property that the narrow review policy refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectionSourceForbiddenClass {
    /// Ambient filesystem, network, process, environment, or device access.
    AmbientIo,
    /// A native ABI or foreign-language input.
    ForeignCode,
    /// An unsafe Rust construct.
    UnsafeRust,
    /// Process-global state or a mutable global cache.
    GlobalState,
    /// A time, randomness, hash-order, or other nondeterministic input.
    Nondeterminism,
    /// Build-time execution without complete reads and selected semantics.
    BuildTimeCode,
}

/// Failure while reviewing or observing exact projection source support.
#[derive(Debug)]
pub enum ProjectionSourceReviewError {
    /// A canonical conformance identity could not be constructed.
    Conformance(ConformanceError),
    /// The neutral live checker owner refused or became unavailable.
    Authority(LiveCheckerError),
    /// The retained build or one of its owner-held resources is no longer current.
    BuildUnavailable(String),
    /// A bounded source or toolchain observation could not be completed.
    ObservationUnavailable(String),
    /// The build owner could not establish its complete consumed-input ledger.
    ConsumedInputsPrerequisite {
        /// Stable prerequisite category from the owning build service.
        kind: ConsumedBuildInputsPrerequisiteKind,
        /// Bounded owner diagnostic.
        detail: String,
    },
    /// A consumed input could not be assigned a sound role under this policy.
    InputClassificationUnavailable {
        /// Retained input owner.
        origin: ConsumedBuildInputOrigin,
        /// Path relative to that owner.
        path: String,
    },
    /// Valid Rust syntax used behavior outside the deliberately closed policy.
    SemanticAnalysisUnavailable {
        /// Exact retained input path.
        path: String,
        /// Stable reason this policy cannot establish semantics.
        detail: &'static str,
    },
    /// A relevant source construct is outside the selected deterministic policy.
    Forbidden {
        /// Refused property class.
        class: ProjectionSourceForbiddenClass,
        /// Exact source-relative specimen path.
        path: String,
        /// Stable diagnostic identifying the rejected construct.
        detail: &'static str,
    },
    /// A reviewed subject, invocation, receipt, or retained input was substituted.
    Substituted(&'static str),
}

impl fmt::Display for ProjectionSourceReviewError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conformance(error) => error.fmt(formatter),
            Self::Authority(error) => error.fmt(formatter),
            Self::BuildUnavailable(detail) | Self::ObservationUnavailable(detail) => {
                detail.fmt(formatter)
            }
            Self::ConsumedInputsPrerequisite { kind, detail } => write!(
                formatter,
                "consumed-build-input prerequisite {kind:?}: {detail}"
            ),
            Self::InputClassificationUnavailable { origin, path } => write!(
                formatter,
                "consumed {origin:?} input has no selected-policy role: {path}"
            ),
            Self::SemanticAnalysisUnavailable { path, detail } => write!(
                formatter,
                "projection source semantics are not established for {path}: {detail}"
            ),
            Self::Forbidden {
                class,
                path,
                detail,
            } => write!(
                formatter,
                "projection source review refused {class:?} in {path}: {detail}"
            ),
            Self::Substituted(role) => {
                write!(formatter, "projection source review substituted {role}")
            }
        }
    }
}

impl std::error::Error for ProjectionSourceReviewError {}

impl From<ConformanceError> for ProjectionSourceReviewError {
    fn from(error: ConformanceError) -> Self {
        Self::Conformance(error)
    }
}

impl From<LiveCheckerError> for ProjectionSourceReviewError {
    fn from(error: LiveCheckerError) -> Self {
        Self::Authority(error)
    }
}

/// Sole strong owner for one installed projection source-review generation.
#[derive(Debug)]
pub(crate) struct ProjectionSourceReviewOwner {
    live: LiveCheckerOwner,
    issuer: LiveCheckerIssuer,
}

/// Weak handle for observing receipts from one exact review-owner generation.
#[derive(Clone, Debug)]
pub struct ProjectionSourceReviewAuthority {
    live: LiveCheckerAuthority,
}

/// Non-serializable support for one exact, still-held projection build.
///
/// The neutral receipt is necessary but insufficient. Verification also enters
/// the retained build callback again and recomputes the exact reviewed closure.
pub struct QualifiedProjectionSourceReview {
    live: LiveCheckerReceipt,
    build: ProjectionBuildReviewInput,
    snapshot: ReviewedProjectionSource,
}

impl fmt::Debug for QualifiedProjectionSourceReview {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("QualifiedProjectionSourceReview")
            .field("invocation", self.live.invocation().id())
            .field("build_receipt", &self.snapshot.build_receipt)
            .finish_non_exhaustive()
    }
}

impl ProjectionSourceReviewOwner {
    /// Boots the exact installed review binding and policy generation.
    pub(crate) fn boot(generation: ContentId) -> Result<Self, ProjectionSourceReviewError> {
        let (live, issuer) =
            LiveCheckerOwner::boot(generation, source_review_binding()?, policy_id()?);
        Ok(Self { live, issuer })
    }

    /// Returns a weak observation handle which cannot keep this owner alive.
    #[must_use]
    pub(crate) fn authority(&self) -> ProjectionSourceReviewAuthority {
        ProjectionSourceReviewAuthority {
            live: self.live.authority(),
        }
    }

    /// Reviews and issues support only while the actual build inputs remain held.
    ///
    /// The review consumes the build owner's canonical input ledger through the
    /// same guarded callback. Incomplete Cargo records, untraced build scripts,
    /// native inputs, or lost retained resources remain typed prerequisites;
    /// readable mount identities never substitute for exact consumed bytes.
    pub(crate) fn review_and_issue(
        &self,
        build: &ProjectionBuildReviewInput,
    ) -> Result<QualifiedProjectionSourceReview, ProjectionSourceReviewError> {
        let snapshot = observe_and_review(build)?;
        let binding = source_review_binding()?;
        let invocation = source_review_invocation(&binding, &snapshot)?;
        self.live.mark_current(&invocation)?;
        let live = self.issuer.issue(
            invocation,
            result_id(&snapshot)?,
            EvidenceGrade::Reproducible,
            provenance_id(&snapshot)?,
            support_id(&snapshot)?,
        )?;
        let qualified = QualifiedProjectionSourceReview {
            live,
            build: build.clone(),
            snapshot,
        };
        qualified.verify_current(&ProjectionSourceReviewAuthority {
            live: self.live.authority(),
        })?;
        Ok(qualified)
    }

    /// Revokes only this exact reviewed build invocation.
    pub(crate) fn revoke(
        &self,
        reviewed: &QualifiedProjectionSourceReview,
    ) -> Result<(), ProjectionSourceReviewError> {
        self.live.revoke(reviewed.live.invocation())?;
        Ok(())
    }
}

impl ProjectionSourceReviewAuthority {
    /// Confirms that the exact selected review owner remains alive.
    pub fn ensure_live(&self) -> Result<(), ProjectionSourceReviewError> {
        self.live.ensure_live()?;
        Ok(())
    }
}

impl QualifiedProjectionSourceReview {
    /// Returns whether this support retains the exact supplied build owner.
    ///
    /// This is deliberately crate-private: downstream callers use the
    /// parent-issued session, not a descriptive build identity, to join A to
    /// native admission.
    #[must_use]
    pub(crate) fn shares_build_owner(&self, expected: &ProjectionBuildReviewInput) -> bool {
        self.build.shares_owner_with(expected)
    }

    /// Returns the exact native source-review invocation.
    pub fn invocation(&self) -> &CheckInvocation {
        self.live.invocation()
    }

    /// Returns the exact reviewed build receipt identity.
    pub const fn build_receipt(&self) -> &ContentId {
        &self.snapshot.build_receipt
    }

    /// Returns the reviewed subject identity for an exact admission join.
    pub fn subject(&self) -> &CheckedSubjectId {
        self.live.invocation().subject()
    }

    /// Returns the immutable owner-issued source-review receipt.
    #[must_use]
    pub const fn receipt(&self) -> &CheckerReceipt {
        self.live.receipt()
    }

    /// Returns the receipt-bound issue-time revocation observation.
    #[must_use]
    pub const fn issue_observation(&self) -> &CheckerRevocationObservation {
        self.live.issue_observation()
    }

    /// Recomputes input support and obtains current revocation from its owner.
    pub fn verify_current(
        &self,
        authority: &ProjectionSourceReviewAuthority,
    ) -> Result<(), ProjectionSourceReviewError> {
        self.live.verify_current(&authority.live)?;
        let current = observe_and_review(&self.build)?;
        if current != self.snapshot {
            return Err(ProjectionSourceReviewError::Substituted("build inputs"));
        }
        if self.live.invocation() != &source_review_invocation(self.live.binding(), &current)? {
            return Err(ProjectionSourceReviewError::Substituted("invocation"));
        }
        Ok(())
    }

    /// Runs an admission join while both receipt and build custody stay current.
    pub fn while_current<T>(
        &self,
        authority: &ProjectionSourceReviewAuthority,
        action: impl FnOnce() -> T,
    ) -> Result<T, ProjectionSourceReviewError> {
        let mut action = Some(action);
        let nested = self.live.while_current(&authority.live, || {
            self.build.with_current(|current| {
                let observed = review_current(current)?;
                if observed != self.snapshot {
                    return Err(ProjectionSourceReviewError::Substituted("build inputs"));
                }
                Ok(action.take().expect("review action runs once")())
            })
        })?;
        nested.map_err(|error| ProjectionSourceReviewError::BuildUnavailable(error.to_string()))?
    }

    /// Runs an admission join only for the exact build owner reviewed here.
    ///
    /// Equal receipts and input hashes cannot substitute another retained owner.
    pub fn while_current_for_build<T>(
        &self,
        authority: &ProjectionSourceReviewAuthority,
        expected_build: &ProjectionBuildReviewInput,
        action: impl FnOnce() -> T,
    ) -> Result<T, ProjectionSourceReviewError> {
        if !self.build.shares_owner_with(expected_build) {
            return Err(ProjectionSourceReviewError::Substituted("build owner"));
        }
        self.while_current(authority, action)
    }

    /// Runs an action while checker liveness and the ALREADY-BORROWED current
    /// build review stay current, without itself entering the retained build's
    /// currentness guard.
    ///
    /// Callers that also need [`QualifiedProjectionCompilerReview`]'s own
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
        authority: &ProjectionSourceReviewAuthority,
        current: &CurrentProjectionBuildReview<'_>,
        action: impl FnOnce() -> T,
    ) -> Result<T, ProjectionSourceReviewError> {
        let mut action = Some(action);
        self.live.while_current(&authority.live, || {
            let observed = review_current(current)?;
            if observed != self.snapshot {
                return Err(ProjectionSourceReviewError::Substituted("build inputs"));
            }
            Ok(action.take().expect("review action runs once")())
        })?
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ReviewedProjectionSource {
    request: ContentId,
    invocation: ContentId,
    readable_inputs: ContentId,
    consumed_inputs: ContentId,
    inputs: Vec<ReviewedConsumedInput>,
    artifact: ContentId,
    build_receipt: ContentId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReviewedInputRole {
    RustSource,
    CargoManifest,
    ResolverLock,
    CargoConfiguration,
    CompilerDependencyRecord,
    CompilerUnitOutput,
    ToolchainTrustRoot,
}

impl ReviewedInputRole {
    const fn label(self) -> &'static str {
        match self {
            Self::RustSource => "rust-source",
            Self::CargoManifest => "cargo-manifest",
            Self::ResolverLock => "resolver-lock",
            Self::CargoConfiguration => "cargo-configuration",
            Self::CompilerDependencyRecord => "compiler-dependency-record",
            Self::CompilerUnitOutput => "compiler-unit-output",
            Self::ToolchainTrustRoot => "toolchain-trust-root",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ReviewedConsumedInput {
    origin: ConsumedBuildInputOrigin,
    immutable_resource: Option<(String, String)>,
    path: String,
    content: ContentId,
    role: ReviewedInputRole,
}

fn observe_and_review(
    build: &ProjectionBuildReviewInput,
) -> Result<ReviewedProjectionSource, ProjectionSourceReviewError> {
    build
        .with_current(review_current)
        .map_err(|error| ProjectionSourceReviewError::BuildUnavailable(error.to_string()))?
}

fn review_current(
    current: &CurrentProjectionBuildReview<'_>,
) -> Result<ReviewedProjectionSource, ProjectionSourceReviewError> {
    let ledger = current
        .consumed_build_inputs()
        .map_err(consumed_inputs_prerequisite)?;
    if ledger.build_receipt() != &current.candidate().build_receipt {
        return Err(ProjectionSourceReviewError::Substituted(
            "consumed-input build receipt",
        ));
    }
    let mut inputs = Vec::with_capacity(ledger.input_count());
    let mut review_failure = None;
    current
        .visit_consumed_build_inputs(|input| {
            if review_failure.is_some() {
                return;
            }
            match review_consumed_input(&input) {
                Ok(reviewed) => inputs.push(reviewed),
                Err(error) => review_failure = Some(error),
            }
        })
        .map_err(build_unavailable)?;
    if let Some(error) = review_failure {
        return Err(error);
    }
    if inputs.len() != ledger.input_count() {
        return Err(ProjectionSourceReviewError::Substituted(
            "consumed-input count",
        ));
    }
    ensure_complete_selected_inputs(current.request(), &inputs)?;
    let request = current.request();
    Ok(ReviewedProjectionSource {
        request: request_datum(request)?
            .content_id()
            .map_err(|_| ConformanceError::NoncanonicalDatum)?,
        invocation: current
            .invocation()
            .binding_datum()
            .content_id()
            .map_err(|_| ConformanceError::NoncanonicalDatum)?,
        readable_inputs: current
            .readable_input_closure()
            .content_id()
            .map_err(|_| ConformanceError::NoncanonicalDatum)?,
        consumed_inputs: ledger.semantic_identity().clone(),
        inputs,
        artifact: current.candidate().content.content_id().clone(),
        build_receipt: current.candidate().build_receipt.content_id().clone(),
    })
}

#[cfg(test)]
#[path = "projection_source_review_tests.rs"]
mod tests;
