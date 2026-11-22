// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

pub(super) fn exact_keys(
    o: &serde_json::Map<String, Value>,
    expected: &[&str],
    label: &str,
) -> Result<(), ProjectionCompilerReviewError> {
    let actual = o.keys().map(String::as_str).collect::<BTreeSet<_>>();
    let expected = expected.iter().copied().collect::<BTreeSet<_>>();
    if actual != expected {
        return report_error(label);
    }
    Ok(())
}
pub(super) fn object<'a>(
    v: &'a Value,
    label: &str,
) -> Result<&'a serde_json::Map<String, Value>, ProjectionCompilerReviewError> {
    v.as_object().ok_or_else(|| unavailable(label))
}
pub(super) fn array<'a>(
    v: Option<&'a Value>,
    label: &str,
) -> Result<&'a [Value], ProjectionCompilerReviewError> {
    let a = v
        .and_then(Value::as_array)
        .ok_or_else(|| unavailable(label))?;
    if a.len() > MAX_EDGES {
        return report_error(label);
    }
    Ok(a)
}
pub(super) fn string<'a>(
    v: Option<&'a Value>,
    label: &str,
) -> Result<&'a str, ProjectionCompilerReviewError> {
    v.and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= 16 * 1024)
        .ok_or_else(|| unavailable(label))
}
pub(super) fn strings(
    v: Option<&Value>,
    label: &str,
) -> Result<Vec<String>, ProjectionCompilerReviewError> {
    array(v, label)?
        .iter()
        .map(|v| string(Some(v), label).map(str::to_owned))
        .collect()
}
pub(super) fn unique_flag(
    args: &[String],
    flag: &str,
) -> Result<String, ProjectionCompilerReviewError> {
    let values = args
        .windows(2)
        .filter(|w| w[0] == flag)
        .map(|w| w[1].clone())
        .collect::<Vec<_>>();
    if values.len() != 1 {
        return report_error(flag);
    }
    Ok(values[0].clone())
}
pub(super) fn unique_source(args: &[String]) -> Result<String, ProjectionCompilerReviewError> {
    let values = args
        .iter()
        .filter(|a| {
            (a.starts_with("/source/") || a.starts_with("/toolchain/")) && a.ends_with(".rs")
        })
        .cloned()
        .collect::<Vec<_>>();
    if values.len() != 1 {
        return report_error("source argument");
    }
    Ok(values[0].clone())
}
pub(super) fn feature_flags(
    args: &[String],
) -> Result<BTreeSet<String>, ProjectionCompilerReviewError> {
    let mut out = BTreeSet::new();
    for w in args.windows(2) {
        if w[0] == "--cfg" {
            if let Some(v) = w[1]
                .strip_prefix("feature=\"")
                .and_then(|v| v.strip_suffix('"'))
            {
                if !out.insert(v.into()) {
                    return report_error("duplicate feature");
                }
            }
        }
    }
    Ok(out)
}

pub(super) fn normalize_crate_type(value: &str) -> String {
    match value {
        "ProcMacro" => "proc-macro".into(),
        other => other.to_ascii_lowercase(),
    }
}
pub(super) fn hex(bytes: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(H[(b >> 4) as usize] as char);
        s.push(H[(b & 15) as usize] as char);
    }
    s
}
pub(super) fn unavailable(label: &str) -> ProjectionCompilerReviewError {
    ProjectionCompilerReviewError::ReportUnavailable(format!(
        "compiler semantic {label} is missing or malformed"
    ))
}
pub(super) fn report_error<T>(label: &str) -> Result<T, ProjectionCompilerReviewError> {
    Err(unavailable(label))
}
