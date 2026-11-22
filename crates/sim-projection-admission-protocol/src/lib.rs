// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Canonical child protocol for native projection admission.
//!
//! This crate deliberately owns only the authenticated producer/reader wire
//! statements, actual loaded-factory observation, and the child session.  The
//! neutral checker, build reviews, confinement issuer, and parent admission
//! authority remain in their respective owner crates.  Protocol statements are
//! descriptive: constructing one never creates admission authority.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::{
    collections::BTreeSet,
    fmt, thread,
    time::{Duration, Instant},
};

use sim_codec_binary::{decode_frame, encode_frame};
use sim_conformance_core::content_id_datum;
use sim_kernel::{CodecId, ContentId, Datum, Expr, Symbol};
use sim_lib_server::{FrameEnvelope, FrameKind, ServerFrame, decode_transport_frame};
use sim_run_core::CliError;

const POLL_INTERVAL: Duration = Duration::from_millis(2);

/// A canonical protocol statement was invalid or its live owner disappeared.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectionAdmissionProtocolError {
    detail: String,
}

impl ProjectionAdmissionProtocolError {
    fn new(detail: impl Into<String>) -> Self {
        Self {
            detail: detail.into(),
        }
    }
}

impl fmt::Display for ProjectionAdmissionProtocolError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.detail)
    }
}

impl std::error::Error for ProjectionAdmissionProtocolError {}

mod activation;
mod evidence;
mod offer;
mod portable;
mod session;
mod wire;

pub use wire::kernel_identity_id;
use wire::*;

pub use evidence::{
    ProjectionConfigurationShapeEvidence, ProjectionFactoryCapture,
    ProjectionFactoryEvidenceVisitor, ProjectionOwnedEvidence,
};
pub use portable::{KernelObjectIdentity, NativeDescriptorMessage, ProjectionAdmissionChannel};

/// Durable phase shared by the parent attempt and activated child session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectionNativeAdmissionPhase {
    /// No transport effect has been attempted.
    Unentered,
    /// The unique parent offer transmission has been attempted.
    Offered,
    /// Exact current C has been received and checked.
    ChildCurrent,
    /// D is issued and retained; provisional delivery may be uncertain.
    ReceiptPending,
    /// The child acknowledged the exact provisional receipt.
    Acknowledged,
    /// The postchecked activation transmission has been attempted.
    Activating,
    /// Handshake is complete and per-operation service is permitted.
    Serving,
    /// Peer EOF ended service before platform terminal reconciliation.
    TerminalPendingReconciliation,
    /// No further protocol messages are allowed.
    Terminal,
    /// A definite protocol refusal ended the session.
    Refused,
    /// A transport or postcheck result is ambiguous and must not be retried.
    Uncertain,
}

/// Canonical descriptive message 6 sent by the retained parent owner.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParentOffer {
    administrative_owner: KernelObjectIdentity,
    attempt: ContentId,
    challenge: ContentId,
    implementation: ContentId,
    complete_input_closure: ContentId,
    expected_capture: ContentId,
    policies: BTreeSet<ContentId>,
}

/// Canonical descriptive message 7 produced from actual retained child C.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChildCurrent {
    attempt: ContentId,
    challenge: ContentId,
    implementation: ContentId,
    complete_input_closure: ContentId,
    capture: ContentId,
    policies: BTreeSet<ContentId>,
    composition: ContentId,
    configuration_shape: ContentId,
    providers: Vec<ContentId>,
    baseline: ContentId,
    graphs: Vec<ContentId>,
    closure: ContentId,
}

/// Canonical descriptive message 8 carrying provisional parent D.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Admitted {
    attempt: ContentId,
    challenge: ContentId,
    child_current: ContentId,
    receipt: ContentId,
    implementation: ContentId,
    complete_input_closure: ContentId,
}

/// Canonical descriptive message 9 acknowledging provisional D.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdmissionAcknowledged {
    attempt: ContentId,
    challenge: ContentId,
    child_current: ContentId,
    receipt: ContentId,
}

/// Canonical descriptive message 10 activating postchecked D.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Activated {
    attempt: ContentId,
    challenge: ContentId,
    child_current: ContentId,
    receipt: ContentId,
    acknowledgement: ContentId,
}

/// Canonical descriptive message 11 completing activation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActivationComplete {
    attempt: ContentId,
    activation: ContentId,
}

/// Canonical four-frame statement for one admitted World operation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OperationStatement {
    attempt: ContentId,
    sequence: u64,
    policy: ContentId,
    implementation: ContentId,
    complete_input_closure: ContentId,
    receipt: ContentId,
}

/// Child-side observation of the actual loaded C factory and composition.
pub struct ProjectionChildFactoryObservation<F: ProjectionFactoryCapture> {
    factory: F,
    policies: BTreeSet<ContentId>,
    composition: ProjectionChildComposition,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ProjectionChildComposition {
    identity: ContentId,
    configuration_shape: ContentId,
    providers: Vec<ContentId>,
    policies: BTreeSet<ContentId>,
    baseline: ContentId,
    graphs: Vec<ContentId>,
    closure: ContentId,
}

/// Descriptive child result of an admitted D receipt.
pub struct ProjectionNativeAdmission {
    attempt: ContentId,
    challenge: ContentId,
    child_current: ContentId,
    receipt: ContentId,
    implementation: ContentId,
    complete_input_closure: ContentId,
}

/// Descriptive parent offer received through the authenticated child channel.
pub struct ProjectionNativeAdmissionOffer {
    offer: ParentOffer,
}

/// Inert activated child session retaining actual C and its admission channel.
pub struct ActivatedProjectionAdmissionSession<C, F>
where
    C: ProjectionAdmissionChannel,
    F: ProjectionFactoryCapture,
{
    channel: C,
    child: ProjectionChildFactoryObservation<F>,
    admission: ProjectionNativeAdmission,
    expected_capture: ContentId,
    policies: BTreeSet<ContentId>,
    next_sequence: u64,
    phase: ProjectionNativeAdmissionPhase,
}

#[cfg(test)]
mod tests;
