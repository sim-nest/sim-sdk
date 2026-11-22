// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

impl Admitted {
    /// Creates message 8 from a parent-issued receipt and exact admitted values.
    pub fn new(
        attempt: ContentId,
        challenge: ContentId,
        child_current: ContentId,
        receipt: ContentId,
        implementation: ContentId,
        complete_input_closure: ContentId,
    ) -> Self {
        Self {
            attempt,
            challenge,
            child_current,
            receipt,
            implementation,
            complete_input_closure,
        }
    }

    /// Decodes and descriptor-binds canonical message 8.
    pub fn from_message(
        message: NativeDescriptorMessage,
    ) -> Result<Self, ProjectionAdmissionProtocolError> {
        let frame = strict_frame(&message, FrameKind::Response, "admitted", 8, Some(7))?;
        let value = frame_datum(&frame)?;
        let fields = node(&value, "admitted-v3", 6)?;
        let admitted = Self::new(
            content_id(field(fields, "attempt")?)?,
            content_id(field(fields, "challenge")?)?,
            content_id(field(fields, "child-current")?)?,
            content_id(field(fields, "receipt")?)?,
            content_id(field(fields, "implementation")?)?,
            content_id(field(fields, "complete-input-closure")?)?,
        );
        message
            .bind_frame(&admitted.frame()?, 0)
            .map_err(protocol)?;
        Ok(admitted)
    }

    /// Encodes the one canonical message-8 frame.
    pub fn frame(&self) -> Result<ServerFrame, ProjectionAdmissionProtocolError> {
        response_frame(
            "admitted",
            8,
            Some(7),
            projection_node(
                "admitted-v3",
                vec![
                    ("attempt", content_id_datum(&self.attempt)),
                    ("challenge", content_id_datum(&self.challenge)),
                    ("child-current", content_id_datum(&self.child_current)),
                    ("receipt", content_id_datum(&self.receipt)),
                    ("implementation", content_id_datum(&self.implementation)),
                    (
                        "complete-input-closure",
                        content_id_datum(&self.complete_input_closure),
                    ),
                ],
            ),
        )
    }

    /// Attempt identity.
    #[must_use]
    pub const fn attempt(&self) -> &ContentId {
        &self.attempt
    }
    /// Challenge identity.
    #[must_use]
    pub const fn challenge(&self) -> &ContentId {
        &self.challenge
    }
    /// Current-C statement identity.
    #[must_use]
    pub const fn child_current(&self) -> &ContentId {
        &self.child_current
    }
    /// Parent-issued D receipt identity.
    #[must_use]
    pub const fn receipt(&self) -> &ContentId {
        &self.receipt
    }
    /// Admitted implementation identity.
    #[must_use]
    pub const fn implementation(&self) -> &ContentId {
        &self.implementation
    }
    /// Admitted complete input closure.
    #[must_use]
    pub const fn complete_input_closure(&self) -> &ContentId {
        &self.complete_input_closure
    }
}

impl AdmissionAcknowledged {
    /// Creates the exact child acknowledgement of message 8.
    #[must_use]
    pub fn new(admitted: &Admitted) -> Self {
        Self {
            attempt: admitted.attempt.clone(),
            challenge: admitted.challenge.clone(),
            child_current: admitted.child_current.clone(),
            receipt: admitted.receipt.clone(),
        }
    }

    /// Decodes and descriptor-binds canonical message 9.
    pub fn from_message(
        message: NativeDescriptorMessage,
    ) -> Result<Self, ProjectionAdmissionProtocolError> {
        let frame = strict_frame(
            &message,
            FrameKind::Response,
            "admission-acknowledged",
            9,
            Some(8),
        )?;
        let value = frame_datum(&frame)?;
        let fields = node(&value, "admission-acknowledged-v2", 4)?;
        let acknowledged = Self {
            attempt: content_id(field(fields, "attempt")?)?,
            challenge: content_id(field(fields, "challenge")?)?,
            child_current: content_id(field(fields, "child-current")?)?,
            receipt: content_id(field(fields, "receipt")?)?,
        };
        message
            .bind_frame(&acknowledged.frame()?, 0)
            .map_err(protocol)?;
        Ok(acknowledged)
    }

    /// Encodes the one canonical message-9 frame.
    pub fn frame(&self) -> Result<ServerFrame, ProjectionAdmissionProtocolError> {
        response_frame("admission-acknowledged", 9, Some(8), self.datum())
    }

    /// Canonical acknowledgement identity.
    pub fn identity(&self) -> Result<ContentId, ProjectionAdmissionProtocolError> {
        self.datum().content_id().map_err(protocol)
    }

    fn datum(&self) -> Datum {
        projection_node(
            "admission-acknowledged-v2",
            vec![
                ("attempt", content_id_datum(&self.attempt)),
                ("challenge", content_id_datum(&self.challenge)),
                ("child-current", content_id_datum(&self.child_current)),
                ("receipt", content_id_datum(&self.receipt)),
            ],
        )
    }

    /// Acknowledged attempt.
    #[must_use]
    pub const fn attempt(&self) -> &ContentId {
        &self.attempt
    }
    /// Acknowledged challenge.
    #[must_use]
    pub const fn challenge(&self) -> &ContentId {
        &self.challenge
    }
    /// Acknowledged current-C statement.
    #[must_use]
    pub const fn child_current(&self) -> &ContentId {
        &self.child_current
    }
    /// Acknowledged D receipt.
    #[must_use]
    pub const fn receipt(&self) -> &ContentId {
        &self.receipt
    }
}

impl Activated {
    /// Creates parent activation after currentness postchecks.
    pub fn new(
        attempt: ContentId,
        challenge: ContentId,
        child_current: ContentId,
        receipt: ContentId,
        acknowledgement: ContentId,
    ) -> Self {
        Self {
            attempt,
            challenge,
            child_current,
            receipt,
            acknowledgement,
        }
    }

    /// Decodes and descriptor-binds canonical message 10.
    pub fn from_message(
        message: NativeDescriptorMessage,
    ) -> Result<Self, ProjectionAdmissionProtocolError> {
        let frame = strict_frame(&message, FrameKind::Response, "activated", 10, Some(9))?;
        let value = frame_datum(&frame)?;
        let fields = node(&value, "activated-v2", 5)?;
        let activated = Self::new(
            content_id(field(fields, "attempt")?)?,
            content_id(field(fields, "challenge")?)?,
            content_id(field(fields, "child-current")?)?,
            content_id(field(fields, "receipt")?)?,
            content_id(field(fields, "acknowledgement")?)?,
        );
        message
            .bind_frame(&activated.frame()?, 0)
            .map_err(protocol)?;
        Ok(activated)
    }

    /// Encodes the one canonical message-10 frame.
    pub fn frame(&self) -> Result<ServerFrame, ProjectionAdmissionProtocolError> {
        response_frame("activated", 10, Some(9), self.datum())
    }

    /// Canonical activation identity.
    pub fn identity(&self) -> Result<ContentId, ProjectionAdmissionProtocolError> {
        self.datum().content_id().map_err(protocol)
    }

    fn datum(&self) -> Datum {
        projection_node(
            "activated-v2",
            vec![
                ("attempt", content_id_datum(&self.attempt)),
                ("challenge", content_id_datum(&self.challenge)),
                ("child-current", content_id_datum(&self.child_current)),
                ("receipt", content_id_datum(&self.receipt)),
                ("acknowledgement", content_id_datum(&self.acknowledgement)),
            ],
        )
    }

    /// Activated attempt.
    #[must_use]
    pub const fn attempt(&self) -> &ContentId {
        &self.attempt
    }
    /// Activated challenge.
    #[must_use]
    pub const fn challenge(&self) -> &ContentId {
        &self.challenge
    }
    /// Activated current-C statement.
    #[must_use]
    pub const fn child_current(&self) -> &ContentId {
        &self.child_current
    }
    /// Activated D receipt.
    #[must_use]
    pub const fn receipt(&self) -> &ContentId {
        &self.receipt
    }
    /// Exact child acknowledgement identity.
    #[must_use]
    pub const fn acknowledgement(&self) -> &ContentId {
        &self.acknowledgement
    }
}

impl ActivationComplete {
    /// Creates the exact child completion of message 10.
    pub fn new(activated: &Activated) -> Result<Self, ProjectionAdmissionProtocolError> {
        Ok(Self {
            attempt: activated.attempt.clone(),
            activation: activated.identity()?,
        })
    }

    /// Decodes and descriptor-binds canonical message 11.
    pub fn from_message(
        message: NativeDescriptorMessage,
    ) -> Result<Self, ProjectionAdmissionProtocolError> {
        let frame = strict_frame(
            &message,
            FrameKind::Response,
            "activation-complete",
            11,
            Some(10),
        )?;
        let value = frame_datum(&frame)?;
        let fields = node(&value, "activation-complete-v2", 2)?;
        let complete = Self {
            attempt: content_id(field(fields, "attempt")?)?,
            activation: content_id(field(fields, "activation")?)?,
        };
        message
            .bind_frame(&complete.frame()?, 0)
            .map_err(protocol)?;
        Ok(complete)
    }

    /// Encodes the one canonical message-11 frame.
    pub fn frame(&self) -> Result<ServerFrame, ProjectionAdmissionProtocolError> {
        response_frame(
            "activation-complete",
            11,
            Some(10),
            projection_node(
                "activation-complete-v2",
                vec![
                    ("attempt", content_id_datum(&self.attempt)),
                    ("activation", content_id_datum(&self.activation)),
                ],
            ),
        )
    }

    /// Completed attempt.
    #[must_use]
    pub const fn attempt(&self) -> &ContentId {
        &self.attempt
    }
    /// Exact activation identity.
    #[must_use]
    pub const fn activation(&self) -> &ContentId {
        &self.activation
    }
}

impl OperationStatement {
    /// Creates a statement from one activated session and selected policy.
    #[must_use]
    pub fn new(
        attempt: ContentId,
        sequence: u64,
        policy: ContentId,
        implementation: ContentId,
        complete_input_closure: ContentId,
        receipt: ContentId,
    ) -> Self {
        Self {
            attempt,
            sequence,
            policy,
            implementation,
            complete_input_closure,
            receipt,
        }
    }

    /// Decodes and binds the next expected begin frame.
    pub fn from_begin(
        message: NativeDescriptorMessage,
        expected_sequence: u64,
    ) -> Result<Self, ProjectionAdmissionProtocolError> {
        let (msg_id, correlate) = operation_ids(expected_sequence, 0)?;
        let frame = strict_frame(&message, FrameKind::Request, "begin", msg_id, correlate)?;
        let value = frame_datum(&frame)?;
        let fields = node(&value, "native-operation-v1", 6)?;
        let sequence = decimal_u64(
            field(fields, "sequence")?,
            "projection operation sequence differs",
        )?;
        if sequence != expected_sequence {
            return Err(ProjectionAdmissionProtocolError::new(
                "projection operation sequence was replayed",
            ));
        }
        let statement = Self::new(
            content_id(field(fields, "attempt")?)?,
            sequence,
            content_id(field(fields, "policy")?)?,
            content_id(field(fields, "implementation")?)?,
            content_id(field(fields, "complete-input-closure")?)?,
            content_id(field(fields, "receipt")?)?,
        );
        message
            .bind_frame(&statement.frame(0, FrameKind::Request, "begin")?, 0)
            .map_err(protocol)?;
        Ok(statement)
    }

    /// Encodes one of the canonical begin/granted/finish/accepted frames.
    pub fn frame(
        &self,
        offset: u64,
        kind: FrameKind,
        role: &str,
    ) -> Result<ServerFrame, ProjectionAdmissionProtocolError> {
        let (msg_id, correlate) = operation_ids(self.sequence, offset)?;
        let mut frame = ServerFrame::new(
            Symbol::qualified("codec", "binary"),
            kind,
            FrameEnvelope {
                role: Some(Symbol::qualified("projection-admission", role)),
                ..FrameEnvelope::default()
            },
            encode_frame(&Expr::from(self.datum())).map_err(protocol)?.0,
        );
        frame.msg_id = Some(msg_id);
        frame.correlate = correlate;
        Ok(frame)
    }

    fn datum(&self) -> Datum {
        projection_node(
            "native-operation-v1",
            vec![
                ("attempt", content_id_datum(&self.attempt)),
                ("sequence", Datum::String(self.sequence.to_string())),
                ("policy", content_id_datum(&self.policy)),
                ("implementation", content_id_datum(&self.implementation)),
                (
                    "complete-input-closure",
                    content_id_datum(&self.complete_input_closure),
                ),
                ("receipt", content_id_datum(&self.receipt)),
            ],
        )
    }

    /// Attempt identity.
    #[must_use]
    pub const fn attempt(&self) -> &ContentId {
        &self.attempt
    }
    /// Operation sequence.
    #[must_use]
    pub const fn sequence(&self) -> u64 {
        self.sequence
    }
    /// Selected policy owner.
    #[must_use]
    pub const fn policy(&self) -> &ContentId {
        &self.policy
    }
    /// Admitted implementation.
    #[must_use]
    pub const fn implementation(&self) -> &ContentId {
        &self.implementation
    }
    /// Admitted complete input closure.
    #[must_use]
    pub const fn complete_input_closure(&self) -> &ContentId {
        &self.complete_input_closure
    }
    /// Admitted D receipt.
    #[must_use]
    pub const fn receipt(&self) -> &ContentId {
        &self.receipt
    }
}
