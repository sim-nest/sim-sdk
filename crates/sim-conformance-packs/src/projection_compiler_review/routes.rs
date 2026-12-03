// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

pub(super) fn validate_process_set(
    reports: &[ParsedReport],
) -> Result<(), ProjectionCompilerReviewError> {
    let first = reports.first().ok_or_else(|| unavailable("report set"))?;
    let mut analyzer = BTreeSet::new();
    let mut bytes = BTreeSet::new();
    for r in reports {
        if (r.cargo_pid, r.cargo_start) != (first.cargo_pid, first.cargo_start)
            || !analyzer.insert((r.analyzer_pid, r.analyzer_start))
            || !bytes.insert(r.bytes_sha256)
        {
            return report_error("report ancestry or uniqueness");
        }
    }
    Ok(())
}
pub(super) fn validate_reachable_closure(
    entry_definition: &str,
    entry_report_index: usize,
    reports: &[ParsedReport],
) -> Result<EntryMatch, ProjectionCompilerReviewError> {
    let mut instances = BTreeMap::new();
    let mut edges = Vec::new();
    let mut matches = Vec::new();
    for (report_index, r) in reports.iter().enumerate() {
        for (symbol, definition) in &r.instances {
            if instances
                .insert(symbol.clone(), definition.clone())
                .is_some()
            {
                return report_error("duplicate cross-unit instance");
            }
        }
        edges.extend(r.edges.iter().cloned());
        matches.extend(
            r.entry_matches
                .iter()
                .cloned()
                .map(|entry| (report_index, entry)),
        );
    }
    if matches.len() != 1
        || matches[0].0 != entry_report_index
        || matches[0].1.definition != entry_definition
        || instances.get(&matches[0].1.symbol) != Some(&matches[0].1.definition)
    {
        return Err(ProjectionCompilerReviewError::SemanticUnavailable(
            "unique reachable entry is unavailable",
        ));
    }
    let mut outgoing = BTreeMap::<String, Vec<String>>::new();
    for edge in edges {
        if !instances.contains_key(&edge.from) || !instances.contains_key(&edge.to) {
            return Err(ProjectionCompilerReviewError::SemanticUnavailable(
                "reachable external summary is unavailable",
            ));
        }
        outgoing.entry(edge.from).or_default().push(edge.to);
    }
    let mut queue = VecDeque::from([matches[0].1.symbol.clone()]);
    let mut reached = BTreeSet::new();
    while let Some(s) = queue.pop_front() {
        if reached.insert(s.clone()) {
            queue.extend(outgoing.remove(&s).unwrap_or_default());
        }
    }
    if outgoing.keys().any(|source| reached.contains(source)) {
        return Err(ProjectionCompilerReviewError::SemanticUnavailable(
            "reachable edge closure is incomplete",
        ));
    }
    Ok(matches.remove(0).1)
}
pub(super) fn match_routes(
    selection: &ProjectionCompilerSemanticSelection,
    reports: &[ParsedReport],
) -> Result<BTreeMap<usize, usize>, ProjectionCompilerReviewError> {
    let mut used = BTreeSet::new();
    let mut routes = BTreeMap::new();
    for route in selection.expected_units() {
        let matches = reports
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                r.crate_name == route.crate_name()
                    && r.target == route.target_triple()
                    && r.crate_types == *route.crate_types()
                    && r.features == *route.features()
                    && r.source == route.source()
            })
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        if matches.len() != 1 || !used.insert(matches[0]) {
            return report_error("report-to-selection routing");
        }
        routes.insert(route.unit_index(), matches[0]);
    }
    if used.len() != reports.len() {
        return report_error("extra report route");
    }
    Ok(routes)
}

pub(super) fn entry_identity_id(
    route: &ProjectionCompilerUnitRoute,
    report: &ParsedReport,
    entry: &EntryMatch,
) -> Result<ContentId, ProjectionCompilerReviewError> {
    Datum::Node {
        tag: Symbol::qualified("projection", "CompilerEntryIdentityV1"),
        fields: vec![
            (Symbol::new("unit-route"), route.canonical_datum()),
            (
                Symbol::new("stable-crate-id"),
                Datum::String(report.stable_crate_id.clone()),
            ),
            (
                Symbol::new("crate-hash"),
                Datum::String(report.crate_hash.clone()),
            ),
            (
                Symbol::new("definition"),
                Datum::String(entry.definition.clone()),
            ),
            (Symbol::new("symbol"), Datum::String(entry.symbol.clone())),
        ],
    }
    .content_id()
    .map_err(|_| ConformanceError::NoncanonicalDatum.into())
}

pub(super) fn route_id(
    route: &ProjectionCompilerUnitRoute,
) -> Result<ContentId, ProjectionCompilerReviewError> {
    Ok(route
        .canonical_datum()
        .content_id()
        .map_err(|_| ConformanceError::NoncanonicalDatum)?)
}
pub(super) fn report_set_id(
    reports: &[ParsedReport],
) -> Result<ContentId, ProjectionCompilerReviewError> {
    let values = reports
        .iter()
        .map(|r| {
            Datum::Vector(vec![
                Datum::Bytes(r.bytes_sha256.to_vec()),
                Datum::Bytes(r.analyzer_sha256.to_vec()),
                Datum::String(r.analyzer_pid.to_string()),
                Datum::String(r.analyzer_start.to_string()),
                Datum::String(r.cargo_pid.to_string()),
                Datum::String(r.cargo_start.to_string()),
            ])
        })
        .collect();
    Ok(Datum::Vector(values)
        .content_id()
        .map_err(|_| ConformanceError::NoncanonicalDatum)?)
}
pub(super) fn classification_set_id(
    reports: &[ParsedReport],
) -> Result<ContentId, ProjectionCompilerReviewError> {
    Ok(Datum::Vector(
        reports
            .iter()
            .map(|r| Datum::Bytes(r.classification.to_vec()))
            .collect(),
    )
    .content_id()
    .map_err(|_| ConformanceError::NoncanonicalDatum)?)
}
