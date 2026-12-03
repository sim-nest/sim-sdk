// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

pub(super) fn review_consumed_input(
    input: &CurrentConsumedBuildInput<'_>,
) -> Result<ReviewedConsumedInput, ProjectionSourceReviewError> {
    review_retained_input(
        input.origin(),
        input.immutable_resource_binding(),
        input.path(),
        input.content(),
        input.bytes(),
        input.is_compiler_output(),
    )
}

pub(super) fn review_retained_input(
    origin: ConsumedBuildInputOrigin,
    immutable_resource: Option<(&str, &str)>,
    path: &[String],
    content: &ContentId,
    bytes: &[u8],
    compiler_output: bool,
) -> Result<ReviewedConsumedInput, ProjectionSourceReviewError> {
    if (origin == ConsumedBuildInputOrigin::ImmutableResource) != immutable_resource.is_some() {
        return Err(ProjectionSourceReviewError::Substituted(
            "immutable consumed-input owner binding",
        ));
    }
    if path.is_empty()
        || path
            .iter()
            .any(|part| part.is_empty() || part == "." || part == ".." || part.contains('/'))
    {
        return Err(
            ProjectionSourceReviewError::InputClassificationUnavailable {
                origin,
                path: path.join("/"),
            },
        );
    }
    let path = path.join("/");
    let role = classify_and_review_input(origin, &path, bytes, compiler_output)?;
    Ok(ReviewedConsumedInput {
        origin,
        immutable_resource: immutable_resource
            .map(|(guest_path, source)| (guest_path.to_owned(), source.to_owned())),
        path,
        content: content.clone(),
        role,
    })
}

fn classify_and_review_input(
    origin: ConsumedBuildInputOrigin,
    path: &str,
    bytes: &[u8],
    compiler_output: bool,
) -> Result<ReviewedInputRole, ProjectionSourceReviewError> {
    if compiler_output {
        if origin != ConsumedBuildInputOrigin::Workspace || bytes.is_empty() {
            return Err(
                ProjectionSourceReviewError::InputClassificationUnavailable {
                    origin,
                    path: path.into(),
                },
            );
        }
        return Ok(ReviewedInputRole::CompilerUnitOutput);
    }
    if path.ends_with(".rs") {
        if path.split('/').next_back() == Some("build.rs") {
            return Err(forbidden(
                ProjectionSourceForbiddenClass::BuildTimeCode,
                path.into(),
                "build-script source requires an owner-issued read trace",
            ));
        }
        review_rust_source(path, bytes)?;
        return Ok(ReviewedInputRole::RustSource);
    }
    if path.split('/').next_back() == Some("Cargo.toml") {
        require_utf8_configuration(path, bytes)?;
        return Ok(ReviewedInputRole::CargoManifest);
    }
    if path.split('/').next_back() == Some("Cargo.lock") {
        require_utf8_configuration(path, bytes)?;
        return Ok(ReviewedInputRole::ResolverLock);
    }
    if path.ends_with(".cargo/config") || path.ends_with(".cargo/config.toml") {
        require_utf8_configuration(path, bytes)?;
        return Ok(ReviewedInputRole::CargoConfiguration);
    }
    if origin == ConsumedBuildInputOrigin::Workspace && path.ends_with(".d") {
        require_utf8_configuration(path, bytes)?;
        return Ok(ReviewedInputRole::CompilerDependencyRecord);
    }
    if matches!(
        origin,
        ConsumedBuildInputOrigin::Toolchain | ConsumedBuildInputOrigin::ImmutableResource
    ) {
        return Ok(ReviewedInputRole::ToolchainTrustRoot);
    }
    if origin == ConsumedBuildInputOrigin::Source {
        return Err(forbidden(
            ProjectionSourceForbiddenClass::AmbientIo,
            path.into(),
            "consumed non-Rust source input is outside the selected policy",
        ));
    }
    Err(
        ProjectionSourceReviewError::InputClassificationUnavailable {
            origin,
            path: path.into(),
        },
    )
}

fn require_utf8_configuration(path: &str, bytes: &[u8]) -> Result<(), ProjectionSourceReviewError> {
    std::str::from_utf8(bytes).map_err(|_| {
        ProjectionSourceReviewError::ObservationUnavailable(format!(
            "consumed configuration is not UTF-8: {path}"
        ))
    })?;
    Ok(())
}

pub(super) fn ensure_complete_selected_inputs(
    request: &NativeBuildRequest,
    inputs: &[ReviewedConsumedInput],
) -> Result<(), ProjectionSourceReviewError> {
    let mut identities = BTreeSet::new();
    for input in inputs {
        if !identities.insert((
            origin_label(input.origin),
            input.immutable_resource.as_ref(),
            input.path.as_str(),
        )) {
            return Err(ProjectionSourceReviewError::Substituted(
                "duplicate consumed input",
            ));
        }
    }
    let selected_manifest = inputs.iter().any(|input| {
        input.origin == ConsumedBuildInputOrigin::Source
            && input.path == request.manifest
            && input.role == ReviewedInputRole::CargoManifest
    });
    let selected_lock = inputs.iter().any(|input| {
        input.origin == ConsumedBuildInputOrigin::Source
            && input.path == "Cargo.lock"
            && input.role == ReviewedInputRole::ResolverLock
    });
    let rust_source = inputs
        .iter()
        .any(|input| input.role == ReviewedInputRole::RustSource);
    if !selected_manifest || !selected_lock {
        return Err(ProjectionSourceReviewError::ConsumedInputsPrerequisite {
            kind: ConsumedBuildInputsPrerequisiteKind::ResolverConfiguration,
            detail: "ledger omits the selected source manifest or resolver lock".into(),
        });
    }
    if !rust_source {
        return Err(ProjectionSourceReviewError::ConsumedInputsPrerequisite {
            kind: ConsumedBuildInputsPrerequisiteKind::CompilerDependencyRecord,
            detail: "ledger identifies no consumed Rust implementation input".into(),
        });
    }
    Ok(())
}

pub(super) fn consumed_inputs_prerequisite(
    prerequisite: &sim_lib_hotload::ConsumedBuildInputsPrerequisite,
) -> ProjectionSourceReviewError {
    ProjectionSourceReviewError::ConsumedInputsPrerequisite {
        kind: prerequisite.kind(),
        detail: prerequisite.detail().into(),
    }
}

pub(super) fn origin_label(origin: ConsumedBuildInputOrigin) -> &'static str {
    match origin {
        ConsumedBuildInputOrigin::Source => "source",
        ConsumedBuildInputOrigin::Toolchain => "toolchain",
        ConsumedBuildInputOrigin::ImmutableResource => "immutable-resource",
        ConsumedBuildInputOrigin::Workspace => "workspace",
    }
}

pub(super) fn review_rust_source(
    path: &str,
    bytes: &[u8],
) -> Result<(), ProjectionSourceReviewError> {
    let text = std::str::from_utf8(bytes).map_err(|_| {
        ProjectionSourceReviewError::ObservationUnavailable(format!(
            "consumed Rust source is not UTF-8: {path}"
        ))
    })?;
    let syntax = syn::parse_file(text).map_err(|_| {
        ProjectionSourceReviewError::SemanticAnalysisUnavailable {
            path: path.into(),
            detail: "consumed Rust input does not parse under the installed review grammar",
        }
    })?;
    let mut reviewer = RustPolicyReview { path, error: None };
    reviewer.visit_file(&syntax);
    reviewer.error.map_or(Ok(()), Err)
}

struct RustPolicyReview<'a> {
    path: &'a str,
    error: Option<ProjectionSourceReviewError>,
}

impl RustPolicyReview<'_> {
    fn unavailable(&mut self, detail: &'static str) {
        if self.error.is_none() {
            self.error = Some(ProjectionSourceReviewError::SemanticAnalysisUnavailable {
                path: self.path.into(),
                detail,
            });
        }
    }

    fn forbid(&mut self, class: ProjectionSourceForbiddenClass, detail: &'static str) {
        if self.error.is_none() {
            self.error = Some(forbidden(class, self.path.into(), detail));
        }
    }

    fn review_path(&mut self, path: &syn::Path) {
        let segments = path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect::<Vec<_>>();
        if let Some((class, detail)) = forbidden_path(&segments) {
            self.forbid(class, detail);
        } else if path.leading_colon.is_some() || segments.len() > 1 {
            self.unavailable("qualified paths are outside the closed value/type namespace");
        }
    }

    fn review_macro(&mut self, node: &syn::Macro) {
        let name = node
            .path
            .segments
            .last()
            .map(|segment| segment.ident.to_string());
        match name.as_deref() {
            Some("include" | "include_bytes" | "include_str" | "env" | "option_env") => self
                .forbid(
                    ProjectionSourceForbiddenClass::AmbientIo,
                    "compile-time ambient input macro",
                ),
            Some("print" | "println" | "eprint" | "eprintln" | "dbg") => self.forbid(
                ProjectionSourceForbiddenClass::AmbientIo,
                "ambient output macro",
            ),
            Some("asm" | "global_asm") => self.forbid(
                ProjectionSourceForbiddenClass::ForeignCode,
                "inline native assembly macro",
            ),
            Some("thread_local") => self.forbid(
                ProjectionSourceForbiddenClass::GlobalState,
                "thread-global state macro",
            ),
            _ => self.unavailable("macro expansion has no selected-policy semantic record"),
        }
    }
}

impl<'ast> Visit<'ast> for RustPolicyReview<'_> {
    fn visit_attribute(&mut self, node: &'ast syn::Attribute) {
        if self.error.is_some() {
            return;
        }
        let safe_inert = [
            "doc",
            "must_use",
            "repr",
            "inline",
            "cold",
            "non_exhaustive",
        ];
        if safe_inert.iter().any(|name| node.path().is_ident(name)) {
            return;
        }
        if node.path().is_ident("proc_macro")
            || node.path().is_ident("proc_macro_attribute")
            || node.path().is_ident("proc_macro_derive")
            || node.path().is_ident("derive")
        {
            self.forbid(
                ProjectionSourceForbiddenClass::BuildTimeCode,
                "procedural or derived expansion lacks selected semantic evidence",
            );
        } else if node.path().is_ident("no_mangle") || node.path().is_ident("export_name") {
            self.forbid(
                ProjectionSourceForbiddenClass::ForeignCode,
                "externally selected symbol export",
            );
        } else {
            self.unavailable("attribute semantics are outside the selected policy");
        }
    }

    fn visit_item(&mut self, node: &'ast syn::Item) {
        if self.error.is_some() {
            return;
        }
        match node {
            syn::Item::Static(_) => self.forbid(
                ProjectionSourceForbiddenClass::GlobalState,
                "process-global static state",
            ),
            syn::Item::ForeignMod(_) => self.forbid(
                ProjectionSourceForbiddenClass::ForeignCode,
                "foreign module declaration",
            ),
            syn::Item::Union(_) => self.forbid(
                ProjectionSourceForbiddenClass::UnsafeRust,
                "union representation requires unsafe interpretation",
            ),
            syn::Item::ExternCrate(_) => {
                self.unavailable("extern-crate aliasing is outside the closed namespace")
            }
            syn::Item::Impl(_) | syn::Item::Trait(_) | syn::Item::TraitAlias(_) => {
                self.unavailable("trait dispatch and operator overloading are outside the policy")
            }
            syn::Item::Use(item) => {
                let segments = use_tree_prefix(&item.tree);
                if let Some((class, detail)) = forbidden_path(&segments) {
                    self.forbid(class, detail);
                } else {
                    self.unavailable("imports can alias behavior outside the closed namespace");
                }
            }
            syn::Item::Macro(item) => self.review_macro(&item.mac),
            syn::Item::Fn(item) if item.sig.unsafety.is_some() => self.forbid(
                ProjectionSourceForbiddenClass::UnsafeRust,
                "unsafe function declaration",
            ),
            syn::Item::Fn(item) if item.sig.abi.is_some() => self.forbid(
                ProjectionSourceForbiddenClass::ForeignCode,
                "foreign ABI function declaration",
            ),
            syn::Item::Verbatim(_) => {
                self.unavailable("unparsed item syntax is outside the selected policy")
            }
            _ => syn::visit::visit_item(self, node),
        }
    }

    fn visit_expr(&mut self, node: &'ast syn::Expr) {
        if self.error.is_some() {
            return;
        }
        match node {
            syn::Expr::Unsafe(_) => self.forbid(
                ProjectionSourceForbiddenClass::UnsafeRust,
                "unsafe expression",
            ),
            syn::Expr::Call(call) => {
                if let syn::Expr::Path(path) = call.func.as_ref() {
                    self.review_path(&path.path);
                }
                if self.error.is_none() {
                    self.unavailable("function-call effects lack a selected call-graph proof");
                }
            }
            syn::Expr::MethodCall(_) => {
                self.unavailable("method dispatch lacks a selected call-graph proof")
            }
            syn::Expr::Macro(node) => self.review_macro(&node.mac),
            syn::Expr::Async(_) | syn::Expr::Await(_) | syn::Expr::Yield(_) => self.forbid(
                ProjectionSourceForbiddenClass::Nondeterminism,
                "unmediated asynchronous scheduling",
            ),
            syn::Expr::ForLoop(_) | syn::Expr::Index(_) | syn::Expr::Try(_) => {
                self.unavailable("implicit trait dispatch lacks a selected call-graph proof")
            }
            syn::Expr::Verbatim(_) => {
                self.unavailable("unparsed expression syntax is outside the selected policy")
            }
            _ => syn::visit::visit_expr(self, node),
        }
    }

    fn visit_path(&mut self, node: &'ast syn::Path) {
        if self.error.is_some() {
            return;
        }
        self.review_path(node);
        if self.error.is_none() {
            syn::visit::visit_path(self, node);
        }
    }

    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        if self.error.is_none() {
            self.review_macro(node);
        }
    }
}

fn use_tree_prefix(tree: &syn::UseTree) -> Vec<String> {
    let mut segments = Vec::new();
    let mut cursor = tree;
    while let syn::UseTree::Path(path) = cursor {
        segments.push(path.ident.to_string());
        cursor = path.tree.as_ref();
    }
    if let syn::UseTree::Name(name) = cursor {
        segments.push(name.ident.to_string());
    }
    segments
}

fn forbidden_path(segments: &[String]) -> Option<(ProjectionSourceForbiddenClass, &'static str)> {
    let starts = |prefix: &[&str]| {
        segments.len() >= prefix.len()
            && segments
                .iter()
                .map(String::as_str)
                .zip(prefix.iter().copied())
                .all(|(actual, expected)| actual == expected)
    };
    if ["fs", "net", "process", "io", "env"]
        .iter()
        .any(|area| starts(&["std", area]))
    {
        Some((
            ProjectionSourceForbiddenClass::AmbientIo,
            "ambient standard-library service",
        ))
    } else if starts(&["std", "thread"])
        || starts(&["std", "time"])
        || starts(&["rand"])
        || starts(&["getrandom"])
        || segments
            .iter()
            .any(|part| part == "HashMap" || part == "HashSet")
    {
        Some((
            ProjectionSourceForbiddenClass::Nondeterminism,
            "unmediated scheduling, time, randomness, or hash order",
        ))
    } else {
        None
    }
}

fn forbidden(
    class: ProjectionSourceForbiddenClass,
    path: String,
    detail: &'static str,
) -> ProjectionSourceReviewError {
    ProjectionSourceReviewError::Forbidden {
        class,
        path,
        detail,
    }
}
pub(super) fn build_unavailable(
    error: sim_lib_hotload::BuildFailure,
) -> ProjectionSourceReviewError {
    ProjectionSourceReviewError::BuildUnavailable(error.to_string())
}
