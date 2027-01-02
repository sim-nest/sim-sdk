//! Public, project-neutral conformance packs.
//!
//! Every checker entrypoint is present. A scope is usable when its scenario
//! calls the frozen executor and checks that result. Every other declared
//! scope returns [`PackVerdict::UnimplementedPack`]. External ports are
//! injected. Release and product command scopes run the one program named by
//! their subject and record that program's output. The packs do not store
//! their own receipts.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod authority;
mod catalog;
mod executor;
mod executor_freeze;
mod executor_scope;
mod executor_support;
mod harness;
mod hot_noop;
#[cfg(test)]
mod progress_note;
mod source_invoke;
// Projection custody stays out of this package build. Its resolver closure is
// not part of the portable checker.
#[cfg(false)]
mod projection_authority;
#[cfg(false)]
mod projection_authority_tests;
#[cfg(false)]
mod projection_compiler_review;
#[cfg(false)]
mod projection_source_review;
mod revocation;

/// The 21 statically bound conformance pack entrypoints.
pub mod packs;

/// Serializes tests that execute `sim-lib-world` union machinery.
///
/// The cold-stage and surfaces checks run the loaded union in
/// process, where proof leaves are memoized in a process-global
/// cache built outside its lock. Concurrent executions under
/// hosted parallel load report proof-failed leaves and wrong
/// surface classifications. One test at a time keeps every
/// assertion unchanged while removing the parallel load.
#[cfg(test)]
pub(crate) fn world_lock() -> std::sync::MutexGuard<'static, ()> {
    static WORLD: std::sync::Mutex<()> = std::sync::Mutex::new(());
    WORLD.lock().unwrap_or_else(|poison| poison.into_inner())
}

pub use authority::{
    MAX_OPERATION_LOCAL_EVIDENCE_BYTES, MAX_OPERATION_LOCAL_EVIDENCE_FACTS,
    MAX_OPERATION_LOCAL_SUPPORT_MEMBERS, OperationLocalAuthority, OperationLocalAuthorityError,
    OperationLocalComparisonIdentities, OperationLocalEvidence, OperationLocalEvidenceError,
    OperationLocalInvoker, OperationLocalOwner, OperationLocalSupportDefinition,
    OperationLocalSupportError, QualifiedOperationLocalCheck,
};
pub use catalog::{PackSpec, all_packs, find_pack};
pub use executor::executor_support_evidence;
pub use executor_freeze::{
    EXECUTOR_CLOSURE_PATHS, WORKSPACE_RESOLVER_LOCK, compiled_executor_closure,
};
pub use harness::{
    CheckObservation, MemorySubject, PackFailure, PackRequest, PackSubject, PackVerdict,
};
#[cfg(false)]
pub use projection_authority::{
    ActivatedProjectionAdmissionSession, ProjectionAdmissionAuthority,
    ProjectionAdmissionAuthorityError, ProjectionAdmissionOwner, ProjectionChildFactoryObservation,
    ProjectionNativeAdmission, ProjectionNativeAdmissionAttempt, ProjectionNativeAdmissionOffer,
    ProjectionNativeAdmissionPhase, ProjectionNativeOperationService, ProjectionParentPreparation,
    ProjectionParentReviewInputs, ProjectionParentReviewSession,
    ProjectionParentReviewSessionPhase, ProjectionSourceReviewPrerequisite,
    QualifiedProjectionAdmissionCheck, VerifiedProjectionProducerRecords,
};
#[cfg(false)]
pub use projection_compiler_review::{
    ProjectionCompilerReviewAuthority, ProjectionCompilerReviewError,
    QualifiedProjectionCompilerReview,
};
#[cfg(false)]
pub use projection_source_review::{
    ProjectionSourceForbiddenClass, ProjectionSourceReviewAuthority, ProjectionSourceReviewError,
    QualifiedProjectionSourceReview,
};
pub use revocation::{
    operation_local_policy_id, owner_revocation_source, projection_admission_policy_id,
};
