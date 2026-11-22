// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

pub(super) fn child_composition_id(
    current: &ChildCurrent,
) -> Result<ContentId, ProjectionAdmissionProtocolError> {
    canonical_protocol_id(
        "retained-factory-composition-v1",
        &[
            current.configuration_shape(),
            &ordered_protocol_id("provider-owners-v1", current.providers())?,
            &ordered_protocol_id(
                "selected-policy-owners-v1",
                &current.policies().iter().cloned().collect::<Vec<_>>(),
            )?,
            current.baseline(),
            &ordered_protocol_id("projection-graph-owners-v1", current.graphs())?,
            current.closure(),
        ],
    )
}

pub(super) fn ordered_projection_id(
    tag: &str,
    identities: &[ContentId],
) -> Result<ContentId, CliError> {
    canonical_projection_id(tag, &identities.iter().collect::<Vec<_>>())
}

pub(super) fn canonical_projection_id(
    tag: &str,
    identities: &[&ContentId],
) -> Result<ContentId, CliError> {
    canonical_node("projection", tag, identities)
        .content_id()
        .map_err(|error| CliError::new(error.to_string()))
}

fn ordered_protocol_id(
    tag: &str,
    ids: &[ContentId],
) -> Result<ContentId, ProjectionAdmissionProtocolError> {
    if ids.is_empty() || ids.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(ProjectionAdmissionProtocolError::new(
            "projection child owner membership is empty, duplicated, or unordered",
        ));
    }
    canonical_protocol_id(tag, &ids.iter().collect::<Vec<_>>())
}

fn canonical_protocol_id(
    tag: &str,
    ids: &[&ContentId],
) -> Result<ContentId, ProjectionAdmissionProtocolError> {
    canonical_node("projection", tag, ids)
        .content_id()
        .map_err(protocol)
}

fn canonical_node(namespace: &str, tag: &str, ids: &[&ContentId]) -> Datum {
    Datum::Node {
        tag: Symbol::qualified(namespace, tag),
        fields: vec![(
            Symbol::new("members"),
            Datum::Vector(
                ids.iter()
                    .map(|identity| content_id_datum(identity))
                    .collect(),
            ),
        )],
    }
}

/// Canonical identity of one platform kernel object.
pub fn kernel_identity_id(
    identity: KernelObjectIdentity,
) -> Result<ContentId, ProjectionAdmissionProtocolError> {
    kernel_identity_datum(identity)
        .content_id()
        .map_err(protocol)
}

pub(super) fn kernel_identity_datum(identity: KernelObjectIdentity) -> Datum {
    projection_node(
        "kernel-object-identity-v1",
        vec![
            ("device", Datum::String(identity.device.to_string())),
            ("inode", Datum::String(identity.inode.to_string())),
        ],
    )
}

pub(super) fn kernel_identity(
    value: &Datum,
) -> Result<KernelObjectIdentity, ProjectionAdmissionProtocolError> {
    let fields = node(value, "kernel-object-identity-v1", 2)?;
    Ok(KernelObjectIdentity {
        device: decimal_u64(
            field(fields, "device")?,
            "projection owner identity differs",
        )?,
        inode: decimal_u64(field(fields, "inode")?, "projection owner identity differs")?,
    })
}

pub(super) fn response_frame(
    role: &str,
    msg_id: u64,
    correlate: Option<u64>,
    payload: Datum,
) -> Result<ServerFrame, ProjectionAdmissionProtocolError> {
    let mut frame = ServerFrame::new(
        Symbol::qualified("codec", "binary"),
        FrameKind::Response,
        FrameEnvelope {
            role: Some(Symbol::qualified("projection-admission", role)),
            ..FrameEnvelope::default()
        },
        encode_frame(&Expr::from(payload)).map_err(protocol)?.0,
    );
    frame.msg_id = Some(msg_id);
    frame.correlate = correlate;
    Ok(frame)
}

pub(super) fn strict_frame(
    message: &NativeDescriptorMessage,
    kind: FrameKind,
    role: &str,
    msg_id: u64,
    correlate: Option<u64>,
) -> Result<ServerFrame, ProjectionAdmissionProtocolError> {
    if !message.descriptors.is_empty() {
        return Err(ProjectionAdmissionProtocolError::new(
            "projection admission statement carried descriptors",
        ));
    }
    let frame = decode_transport_frame(&message.bytes).map_err(protocol)?;
    if frame.codec != Symbol::qualified("codec", "binary")
        || frame.kind != kind
        || frame.envelope
            != (FrameEnvelope {
                role: Some(Symbol::qualified("projection-admission", role)),
                ..FrameEnvelope::default()
            })
        || frame.msg_id != Some(msg_id)
        || frame.correlate != correlate
    {
        return Err(ProjectionAdmissionProtocolError::new(
            "projection admission statement envelope differs",
        ));
    }
    Ok(frame)
}

pub(super) fn frame_datum(frame: &ServerFrame) -> Result<Datum, ProjectionAdmissionProtocolError> {
    let (_, expression) = decode_frame(CodecId(0), &frame.payload).map_err(protocol)?;
    Datum::try_from(expression).map_err(protocol)
}

pub(super) fn receive_child_until<C: ProjectionAdmissionChannel>(
    channel: &C,
    deadline: Instant,
) -> Result<NativeDescriptorMessage, ProjectionAdmissionProtocolError> {
    loop {
        if Instant::now() >= deadline {
            return Err(ProjectionAdmissionProtocolError::new(
                "projection admission response deadline expired",
            ));
        }
        match channel.receive()? {
            Some(message) => return Ok(message),
            None => thread::sleep(POLL_INTERVAL),
        }
    }
}

pub(super) fn receive_child_bound_until<C: ProjectionAdmissionChannel>(
    channel: &C,
    expected: &ServerFrame,
    deadline: Instant,
) -> Result<(), ProjectionAdmissionProtocolError> {
    receive_child_until(channel, deadline)?
        .bind_frame(expected, 0)
        .map(|_| ())
        .map_err(protocol)
}

pub(super) fn operation_ids(
    sequence: u64,
    offset: u64,
) -> Result<(u64, Option<u64>), ProjectionAdmissionProtocolError> {
    if offset > 3 {
        return Err(ProjectionAdmissionProtocolError::new(
            "projection operation frame offset differs",
        ));
    }
    let base = sequence
        .checked_mul(4)
        .and_then(|value| value.checked_add(12))
        .ok_or_else(|| {
            ProjectionAdmissionProtocolError::new("projection operation sequence exhausted")
        })?;
    let msg_id = base.checked_add(offset).ok_or_else(|| {
        ProjectionAdmissionProtocolError::new("projection operation sequence exhausted")
    })?;
    let correlate = if offset == 0 && sequence == 0 {
        Some(10)
    } else if offset == 0 {
        Some(base - 1)
    } else {
        Some(msg_id - 1)
    };
    Ok((msg_id, correlate))
}

pub(super) fn projection_node(tag: &str, fields: Vec<(&str, Datum)>) -> Datum {
    Datum::Node {
        tag: Symbol::qualified("projection-admission", tag),
        fields: fields
            .into_iter()
            .map(|(name, value)| (Symbol::new(name), value))
            .collect(),
    }
}

pub(super) fn node<'a>(
    value: &'a Datum,
    tag: &str,
    count: usize,
) -> Result<&'a [(Symbol, Datum)], ProjectionAdmissionProtocolError> {
    match value {
        Datum::Node {
            tag: actual,
            fields,
        } if actual == &Symbol::qualified("projection-admission", tag) && fields.len() == count => {
            Ok(fields)
        }
        _ => Err(ProjectionAdmissionProtocolError::new(
            "projection admission statement schema differs",
        )),
    }
}

pub(super) fn field<'a>(
    fields: &'a [(Symbol, Datum)],
    name: &str,
) -> Result<&'a Datum, ProjectionAdmissionProtocolError> {
    let key = Symbol::new(name);
    let mut values = fields.iter().filter(|(candidate, _)| candidate == &key);
    let value = values.next().map(|(_, value)| value).ok_or_else(|| {
        ProjectionAdmissionProtocolError::new("projection admission statement field is absent")
    })?;
    if values.next().is_some() {
        return Err(ProjectionAdmissionProtocolError::new(
            "projection admission statement field is duplicated",
        ));
    }
    Ok(value)
}

pub(super) fn content_id(value: &Datum) -> Result<ContentId, ProjectionAdmissionProtocolError> {
    let Datum::Node { tag, fields } = value else {
        return Err(ProjectionAdmissionProtocolError::new(
            "projection admission content identity differs",
        ));
    };
    if tag != &Symbol::qualified("conformance", "content-id-v1") || fields.len() != 2 {
        return Err(ProjectionAdmissionProtocolError::new(
            "projection admission content identity differs",
        ));
    }
    let algorithm = match qualified_field(fields, "conformance", "algorithm")? {
        Datum::Symbol(value) => value.clone(),
        _ => {
            return Err(ProjectionAdmissionProtocolError::new(
                "projection admission content algorithm differs",
            ));
        }
    };
    let bytes = match qualified_field(fields, "conformance", "digest")? {
        Datum::Bytes(value) if value.len() == 32 => <[u8; 32]>::try_from(value.as_slice())
            .map_err(|_| {
                ProjectionAdmissionProtocolError::new("projection admission content digest differs")
            })?,
        _ => {
            return Err(ProjectionAdmissionProtocolError::new(
                "projection admission content digest differs",
            ));
        }
    };
    Ok(ContentId::from_bytes(algorithm, bytes))
}

fn qualified_field<'a>(
    fields: &'a [(Symbol, Datum)],
    namespace: &str,
    name: &str,
) -> Result<&'a Datum, ProjectionAdmissionProtocolError> {
    let key = Symbol::qualified(namespace, name);
    let mut values = fields.iter().filter(|(candidate, _)| candidate == &key);
    let value = values.next().map(|(_, value)| value).ok_or_else(|| {
        ProjectionAdmissionProtocolError::new("projection admission content field is absent")
    })?;
    if values.next().is_some() {
        return Err(ProjectionAdmissionProtocolError::new(
            "projection admission content field is duplicated",
        ));
    }
    Ok(value)
}

pub(super) fn policy_set(
    value: &Datum,
) -> Result<BTreeSet<ContentId>, ProjectionAdmissionProtocolError> {
    let Datum::Vector(values) = value else {
        return Err(ProjectionAdmissionProtocolError::new(
            "projection admission policy set differs",
        ));
    };
    let policies = values
        .iter()
        .map(content_id)
        .collect::<Result<BTreeSet<_>, _>>()?;
    require_nonempty_set(&policies, "projection admission policy set is empty")?;
    if policies.len() != values.len() {
        return Err(ProjectionAdmissionProtocolError::new(
            "projection admission policy set contains duplicates",
        ));
    }
    Ok(policies)
}

pub(super) fn ordered_ids(
    value: &Datum,
) -> Result<Vec<ContentId>, ProjectionAdmissionProtocolError> {
    let Datum::Vector(values) = value else {
        return Err(ProjectionAdmissionProtocolError::new(
            "projection admission owner sequence differs",
        ));
    };
    let ids = values
        .iter()
        .map(content_id)
        .collect::<Result<Vec<_>, _>>()?;
    if ids.is_empty() || ids.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(ProjectionAdmissionProtocolError::new(
            "projection admission owner sequence is empty, duplicated, or unordered",
        ));
    }
    Ok(ids)
}

pub(super) fn require_nonempty_set<T>(
    set: &BTreeSet<T>,
    detail: &str,
) -> Result<(), ProjectionAdmissionProtocolError> {
    if set.is_empty() {
        Err(ProjectionAdmissionProtocolError::new(detail))
    } else {
        Ok(())
    }
}

pub(super) fn ids_datum(ids: &BTreeSet<ContentId>) -> Datum {
    Datum::Vector(ids.iter().map(content_id_datum).collect())
}

pub(super) fn ordered_ids_datum(ids: &[ContentId]) -> Datum {
    Datum::Vector(ids.iter().map(content_id_datum).collect())
}

pub(super) fn decimal_u64(
    value: &Datum,
    detail: &str,
) -> Result<u64, ProjectionAdmissionProtocolError> {
    match value {
        Datum::String(value)
            if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            value
                .parse::<u64>()
                .map_err(|_| ProjectionAdmissionProtocolError::new(detail))
        }
        _ => Err(ProjectionAdmissionProtocolError::new(detail)),
    }
}

pub(super) fn protocol(error: impl fmt::Display) -> ProjectionAdmissionProtocolError {
    ProjectionAdmissionProtocolError::new(error.to_string())
}
