// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

pub(super) fn parse_report(
    report: &dyn sim_lib_exec::SandboxCompilerSemanticReport,
    selection: &ProjectionCompilerSemanticSelection,
    request: &NativeBuildRequest,
) -> Result<ParsedReport, ProjectionCompilerReviewError> {
    let bytes = report
        .read()
        .map_err(|e| ProjectionCompilerReviewError::ReportUnavailable(e.reason))?;
    if bytes.is_empty()
        || bytes.len() > MAX_REPORT_BYTES
        || bytes.len() > selection.maximum_report_bytes()
    {
        return report_error("report byte bound");
    }
    if report.analyzer_sha256() != selection.analyzer_sha256()
        || report.analyzer_pid() == 0
        || report.analyzer_start_time_ticks() == 0
        || report.cargo_pid() == 0
        || report.cargo_start_time_ticks() == 0
    {
        return report_error("analyzer or process identity");
    }
    let root: Value = serde_json::from_slice(&bytes).map_err(|_| {
        ProjectionCompilerReviewError::ReportUnavailable("report is not JSON".into())
    })?;
    let root_object = object(&root, "root")?;
    exact_keys(
        root_object,
        &[
            "schema",
            "analyzer",
            "invocation",
            "unit",
            "entry_definition",
            "entry_matches",
            "instances",
            "edges",
            "hazards",
            "statics",
            "global_assembly",
            "operation_classification",
            "completeness",
        ],
        "root",
    )?;
    if string(root_object.get("schema"), "schema")? != SCHEMA {
        return report_error("v4 schema");
    }
    let analyzer = object(
        root_object
            .get("analyzer")
            .ok_or_else(|| unavailable("analyzer"))?,
        "analyzer",
    )?;
    exact_keys(analyzer, &["executable_sha256", "schema"], "analyzer")?;
    if string(analyzer.get("schema"), "analyzer schema")? != SCHEMA
        || string(analyzer.get("executable_sha256"), "analyzer digest")?
            != hex(&selection.analyzer_sha256())
    {
        return report_error("analyzer binding");
    }
    let invocation = object(
        root_object
            .get("invocation")
            .ok_or_else(|| unavailable("invocation"))?,
        "invocation",
    )?;
    exact_keys(
        invocation,
        &[
            "arguments",
            "environment",
            "target",
            "crate_types",
            "toolchain_owner",
        ],
        "invocation",
    )?;
    let arguments = strings(invocation.get("arguments"), "arguments")?;
    validate_report_environment(invocation.get("environment"), request)?;
    if invocation.get("toolchain_owner").and_then(Value::as_str)
        != Some(request.toolchain.content.as_str())
    {
        return report_error("toolchain owner binding");
    }
    let crate_name = unique_flag(&arguments, "--crate-name")?;
    let source = unique_source(&arguments)?;
    let features = feature_flags(&arguments)?;
    let target = string(invocation.get("target"), "target")?.into();
    let crate_types = strings(invocation.get("crate_types"), "crate types")?
        .into_iter()
        .map(|value| normalize_crate_type(&value))
        .collect();
    let unit = object(
        root_object.get("unit").ok_or_else(|| unavailable("unit"))?,
        "unit",
    )?;
    exact_keys(
        unit,
        &["crate_name", "stable_crate_id", "crate_hash"],
        "unit",
    )?;
    let stable_crate_id = string(unit.get("stable_crate_id"), "stable crate")?.to_owned();
    let crate_hash = string(unit.get("crate_hash"), "crate hash")?.to_owned();
    if string(unit.get("crate_name"), "unit crate")? != crate_name
        || stable_crate_id.len() != 16
        || crate_hash.is_empty()
    {
        return report_error("unit identity");
    }
    if string(root_object.get("entry_definition"), "entry definition")?
        != selection.entry_definition()
    {
        return report_error("entry binding");
    }
    if !array(root_object.get("hazards"), "hazards")?.is_empty()
        || !array(root_object.get("statics"), "statics")?.is_empty()
        || !array(root_object.get("global_assembly"), "global assembly")?.is_empty()
    {
        return Err(ProjectionCompilerReviewError::SemanticUnavailable(
            "hazard, static, or assembly remains",
        ));
    }
    let entry_matches = parse_entry_matches(root_object.get("entry_matches"))?;
    let (instances, instance_kinds) = parse_instances(root_object.get("instances"))?;
    let edges = parse_edges(root_object.get("edges"))?;
    let classification = validate_classification(root_object.get("operation_classification"))?;
    validate_completeness(root_object.get("completeness"))?;
    validate_structural_counts(
        &classification.counts,
        instances.len(),
        &instance_kinds,
        &edges,
    )?;
    Ok(ParsedReport {
        bytes_sha256: Sha256::digest(&bytes).into(),
        analyzer_sha256: report.analyzer_sha256(),
        analyzer_pid: report.analyzer_pid(),
        analyzer_start: report.analyzer_start_time_ticks(),
        cargo_pid: report.cargo_pid(),
        cargo_start: report.cargo_start_time_ticks(),
        crate_name,
        stable_crate_id,
        crate_hash,
        target,
        crate_types,
        features,
        source,
        entry_matches,
        instances,
        edges,
        classification: classification.identity,
    })
}

#[derive(Debug)]
struct ValidatedClassification {
    identity: [u8; 32],
    counts: BTreeMap<String, u64>,
}

fn validate_classification(
    value: Option<&Value>,
) -> Result<ValidatedClassification, ProjectionCompilerReviewError> {
    let value = value.ok_or_else(|| unavailable("operation classification"))?;
    let o = object(value, "operation classification")?;
    exact_keys(
        o,
        &[
            "taxonomy",
            "policy",
            "policy_entries",
            "counts",
            "inspected_operations",
            "classified_operations",
            "refused_operations",
            "identity_sha256",
        ],
        "operation classification",
    )?;
    if string(o.get("taxonomy"), "taxonomy")? != TAXONOMY
        || string(o.get("policy"), "policy")? != CLASSIFICATION_POLICY
    {
        return report_error("classification policy identity");
    }
    let entries = array(o.get("policy_entries"), "policy entries")?;
    if entries.len() != POLICY.len() {
        return report_error("classification policy cardinality");
    }
    for (value, (category, disposition)) in entries.iter().zip(POLICY) {
        let entry = object(value, "policy entry")?;
        exact_keys(entry, &["category", "disposition"], "policy entry")?;
        let expected = match disposition {
            Disposition::Allow => "allow",
            Disposition::RefuseLocalSlice => "refuse-local-slice",
        };
        if string(entry.get("category"), "policy category")? != *category
            || string(entry.get("disposition"), "policy disposition")? != expected
        {
            return report_error("classification policy entry");
        }
    }
    let counts = object(
        o.get("counts")
            .ok_or_else(|| unavailable("classification counts"))?,
        "classification counts",
    )?;
    if counts.len() != POLICY.len() {
        return report_error("classification count cardinality");
    }
    let mut inspected = 0_u64;
    let mut refused = 0_u64;
    let mut validated_counts = BTreeMap::new();
    for (category, disposition) in POLICY {
        let count = counts
            .get(*category)
            .and_then(Value::as_u64)
            .ok_or_else(|| unavailable("classification count"))?;
        inspected = inspected
            .checked_add(count)
            .ok_or_else(|| unavailable("classification count overflow"))?;
        if *disposition == Disposition::RefuseLocalSlice {
            refused = refused
                .checked_add(count)
                .ok_or_else(|| unavailable("refused count overflow"))?;
        }
        validated_counts.insert((*category).to_owned(), count);
    }
    if o.get("inspected_operations").and_then(Value::as_u64) != Some(inspected)
        || o.get("classified_operations").and_then(Value::as_u64) != Some(inspected)
        || o.get("refused_operations").and_then(Value::as_u64) != Some(refused)
        || refused != 0
    {
        return Err(ProjectionCompilerReviewError::SemanticUnavailable(
            "classification totals are incomplete or refused",
        ));
    }
    let entries_json = POLICY.iter().map(|(category, disposition)| json!({"category": category, "disposition": match disposition { Disposition::Allow => "allow", Disposition::RefuseLocalSlice => "refuse-local-slice" }})).collect::<Vec<_>>();
    let identity_input = json!({"taxonomy": TAXONOMY, "policy": CLASSIFICATION_POLICY, "policy_entries": entries_json, "counts": counts, "inspected_operations": inspected, "classified_operations": inspected, "refused_operations": refused});
    let digest: [u8; 32] = Sha256::digest(
        serde_json::to_vec(&identity_input)
            .map_err(|_| unavailable("classification identity encoding"))?,
    )
    .into();
    if string(o.get("identity_sha256"), "classification identity")? != hex(&digest) {
        return report_error("classification identity digest");
    }
    Ok(ValidatedClassification {
        identity: digest,
        counts: validated_counts,
    })
}

fn validate_structural_counts(
    counts: &BTreeMap<String, u64>,
    instances: usize,
    instance_kinds: &BTreeMap<String, u64>,
    edges: &[ParsedEdge],
) -> Result<(), ProjectionCompilerReviewError> {
    let instances = u64::try_from(instances).map_err(|_| unavailable("instance count"))?;
    if counts.get("mono-item.function") != Some(&instances)
        || counts.get("instance.mir-body") != Some(&instances)
    {
        return report_error("instance classification accounting");
    }
    let instance_kind_total = POLICY
        .iter()
        .filter(|(category, _)| category.starts_with("instance-kind."))
        .try_fold(0_u64, |sum, (category, _)| {
            sum.checked_add(counts[&(*category).to_owned()])
                .ok_or_else(|| unavailable("instance-kind count overflow"))
        })?;
    if instance_kind_total != instances {
        return report_error("instance-kind classification accounting");
    }
    for (kind, count) in instance_kinds {
        let category = format!("instance-kind.{kind}");
        if counts.get(&category) != Some(count) {
            return report_error("instance kind-to-classification accounting");
        }
    }
    let calls = counts["terminator.call"]
        .checked_add(counts["terminator.tail-call"])
        .ok_or_else(|| unavailable("call count overflow"))?;
    let resolved_calls = counts["call-target.direct"]
        .checked_add(counts["call-target.trait"])
        .ok_or_else(|| unavailable("resolved call count overflow"))?;
    let resolved_edges = edges
        .iter()
        .filter(|edge| {
            matches!(
                edge.kind.as_str(),
                "resolved-direct-call" | "resolved-trait-call"
            )
        })
        .count();
    if calls != resolved_calls || usize::try_from(calls).ok() != Some(resolved_edges) {
        return report_error("call-edge classification accounting");
    }
    Ok(())
}

fn validate_report_environment(
    value: Option<&Value>,
    request: &NativeBuildRequest,
) -> Result<(), ProjectionCompilerReviewError> {
    let actual = object(
        value.ok_or_else(|| unavailable("invocation environment"))?,
        "invocation environment",
    )?;
    if actual.len() > 4_096 {
        return report_error("invocation environment bound");
    }
    let mut expected = BTreeMap::new();
    for (key, value) in &request.toolchain.environment {
        if key.starts_with("CARGO_CFG_")
            || key.starts_with("CARGO_FEATURE_")
            || matches!(
                key.as_str(),
                "CARGO_ENCODED_RUSTFLAGS"
                    | "RUSTFLAGS"
                    | "RUSTC"
                    | "RUSTC_WRAPPER"
                    | "RUSTC_WORKSPACE_WRAPPER"
                    | "CC"
                    | "CXX"
                    | "AR"
                    | "CFLAGS"
                    | "CXXFLAGS"
                    | "LDFLAGS"
                    | "TARGET"
                    | "HOST"
                    | "OPT_LEVEL"
                    | "DEBUG"
                    | "PROFILE"
                    | "SIM_PROJECTION_TOOLCHAIN_ID"
            )
        {
            if expected.insert(key.as_str(), value.as_str()).is_some() {
                return report_error("duplicate selected environment");
            }
        }
    }
    if expected.get("SIM_PROJECTION_TOOLCHAIN_ID") != Some(&request.toolchain.content.as_str())
        || actual.len() != expected.len()
        || actual.iter().any(|(key, value)| match value.as_str() {
            Some(value) => expected.get(key.as_str()) != Some(&value),
            None => true,
        })
    {
        return report_error("invocation environment binding");
    }
    Ok(())
}

fn validate_completeness(value: Option<&Value>) -> Result<(), ProjectionCompilerReviewError> {
    let o = object(
        value.ok_or_else(|| unavailable("completeness"))?,
        "completeness",
    )?;
    exact_keys(
        o,
        &[
            "local_slice_resolved",
            "admission_complete",
            "unresolved",
            "admission_prerequisites",
            "instance_limit",
            "edge_limit",
        ],
        "completeness",
    )?;
    if o.get("local_slice_resolved").and_then(Value::as_bool) != Some(true)
        || o.get("admission_complete").and_then(Value::as_bool) != Some(false)
        || o.get("instance_limit").and_then(Value::as_u64) != Some(16_384)
        || o.get("edge_limit").and_then(Value::as_u64) != Some(131_072)
        || !array(o.get("unresolved"), "unresolved")?.is_empty()
    {
        return Err(ProjectionCompilerReviewError::SemanticUnavailable(
            "local slice is unresolved",
        ));
    }
    let actual = strings(o.get("admission_prerequisites"), "admission prerequisites")?
        .into_iter()
        .collect::<BTreeSet<_>>();
    let expected = [
        "owner-held-report-channel",
        "complete-external-summary-closure",
        "build-script-and-proc-macro-linkage",
        "final-native-link-participants",
        "artifact-build-receipt-and-input-ledger-owner-binding",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    if actual != expected {
        return report_error("v3 admission prerequisite contract");
    }
    Ok(())
}

fn parse_entry_matches(
    value: Option<&Value>,
) -> Result<Vec<EntryMatch>, ProjectionCompilerReviewError> {
    array(value, "entry matches")?
        .iter()
        .map(|value| {
            let entry = object(value, "entry match")?;
            exact_keys(entry, &["definition", "symbol"], "entry match")?;
            Ok(EntryMatch {
                definition: string(entry.get("definition"), "entry definition")?.to_owned(),
                symbol: string(entry.get("symbol"), "entry symbol")?.to_owned(),
            })
        })
        .collect()
}

fn parse_instances(
    value: Option<&Value>,
) -> Result<(BTreeMap<String, String>, BTreeMap<String, u64>), ProjectionCompilerReviewError> {
    let mut out = BTreeMap::new();
    let mut kinds = BTreeMap::<String, u64>::new();
    let values = array(value, "instances")?;
    if values.len() > MAX_REPORTS {
        return report_error("instance bound");
    }
    for item in values {
        let o = object(item, "instance")?;
        exact_keys(o, &["symbol", "definition", "kind", "local"], "instance")?;
        let symbol = string(o.get("symbol"), "instance symbol")?.to_owned();
        let definition = string(o.get("definition"), "instance definition")?.to_owned();
        if out.insert(symbol, definition).is_some() {
            return report_error("duplicate instance");
        }
        let kind = string(o.get("kind"), "instance kind")?;
        if !POLICY
            .iter()
            .any(|(category, _)| *category == format!("instance-kind.{kind}"))
        {
            return report_error("instance kind taxonomy");
        }
        let count = kinds.entry(kind.to_owned()).or_default();
        *count = count
            .checked_add(1)
            .ok_or_else(|| unavailable("instance kind count overflow"))?;
        o.get("local")
            .and_then(Value::as_bool)
            .ok_or_else(|| unavailable("instance locality"))?;
    }
    Ok((out, kinds))
}
fn parse_edges(value: Option<&Value>) -> Result<Vec<ParsedEdge>, ProjectionCompilerReviewError> {
    let mut out = Vec::new();
    let values = array(value, "edges")?;
    if values.len() > MAX_EDGES {
        return report_error("edge bound");
    }
    for item in values {
        let o = object(item, "edge")?;
        exact_keys(
            o,
            &[
                "from",
                "to",
                "kind",
                "trait_definition",
                "abi",
                "unsafe_call",
                "unwind",
                "ambient_class",
            ],
            "edge",
        )?;
        let from = string(o.get("from"), "edge source")?.to_owned();
        let to = string(o.get("to"), "edge target")?.to_owned();
        let kind = string(o.get("kind"), "edge kind")?.to_owned();
        if o.get("unsafe_call").and_then(Value::as_bool) != Some(false)
            || o.get("ambient_class") != Some(&Value::Null)
        {
            return Err(ProjectionCompilerReviewError::SemanticUnavailable(
                "unsafe, ambient, or unresolved edge",
            ));
        }
        match kind.as_str() {
            "resolved-direct-call" => {
                if o.get("trait_definition") != Some(&Value::Null)
                    || o.get("abi").and_then(Value::as_str).is_none()
                {
                    return report_error("direct-call edge metadata");
                }
            }
            "resolved-trait-call" => {
                string(o.get("trait_definition"), "trait definition")?;
                string(o.get("abi"), "call ABI")?;
            }
            _ => {
                return Err(ProjectionCompilerReviewError::SemanticUnavailable(
                    "unsupported or refused edge class remains",
                ));
            }
        }
        string(o.get("unwind"), "edge unwind")?;
        out.push(ParsedEdge { from, to, kind });
    }
    Ok(out)
}
