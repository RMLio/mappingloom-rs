//! The canonical RML-KGC translator:
//! it normalizes a mapping and translates the normal form into an `algemaploom-plan` plan,
//! following Algorithms 1–3 of Min & Hartig, adapted to RML-KGC (see HANDBOOK: The canonical pipeline).
//!
//! Each normalized triples map becomes one branch:
//! a Read and an Iterate of its logical source,
//! an Extend that binds its subject, predicate, object and graph
//! (for a referencing object map, the object after a Join with the parent's Iterate),
//! a Project
//! and a Serializer, which writes to the Targets of the triples map's logical
//! targets, or else to the default Target.
//! A triples map without predicate-object maps whose subject map is a gather
//! map becomes a branch whose Serializer writes its collections only.

mod mapping;
mod source;
mod target;
mod term_map;
mod triples_map;
mod view;
mod vocab;

use std::fmt::Display;

use algemaploom_plan::{
    Operator, Plan, Root, TargetAccess, TargetDescription, TargetOp,
};
use mapping::Mapping;
use normalizer::NormalizerError;

/// What kind of problem an [`Error`] reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The mapping is not valid Turtle.
    Syntax,
    /// The mapping violates RML-KGC.
    Mapping,
    /// The mapping is valid, but the translator doesn't handle a feature it
    /// uses yet.
    Unsupported,
    /// A bug in the translator or the normalizer.
    Internal,
}

/// A translation error, with a code that is stable within its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    pub code: &'static str,
    pub message: String,
    /// The node of the original mapping document the error concerns.
    pub origin: Option<String>,
}

impl Error {
    fn new(kind: ErrorKind, code: &'static str, message: String) -> Self {
        Self {
            kind,
            code,
            message,
            origin: None,
        }
    }

    fn at(self, origin: String) -> Self {
        Self {
            origin: Some(origin),
            ..self
        }
    }
}

impl Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for Error {}

/// Translates an RML-KGC mapping in Turtle. `base_iri` is the processor's
/// base IRI, which every triples map without `rml:baseIRI` takes.
/// `document_iri` is the IRI the mapping was read from: it resolves the
/// relative IRIs of the document, and nothing else. Every error found is reported, one or more per triples map.
pub fn translate(
    mapping: &str,
    base_iri: Option<&str>,
    document_iri: Option<&str>,
) -> Result<Plan, Vec<Error>> {
    let normal_form =
        normalizer::normalize_kgc(mapping, base_iri, document_iri).map_err(
            |err| {
                let (kind, code) = match err {
                    NormalizerError::RDFParse(_) => {
                        (ErrorKind::Syntax, "invalid-turtle")
                    }
                    _ => (ErrorKind::Internal, "normalizer"),
                };
                let message = match std::error::Error::source(&err) {
                    Some(source) => format!("{err}: {source}"),
                    None => err.to_string(),
                };
                vec![Error::new(kind, code, message)]
            },
        )?;
    let mapping = Mapping::new(normal_form);
    let mut branches = Vec::new();
    let mut errors = Vec::new();
    for triples_map in mapping.triples_maps() {
        match triples_map::translate(&mapping, triples_map) {
            Ok(branch) => branches.push(branch),
            Err(found) => errors.extend(found),
        }
    }
    for triples_map in mapping.triples_maps_without_pom() {
        if triples_map::has_collections(&mapping, triples_map) {
            match triples_map::collections(&mapping, triples_map) {
                Ok(branch) => branches.push(branch),
                Err(found) => errors.extend(found),
            }
        } else {
            errors.extend(
                triples_map::check_subject_map(&mapping, triples_map).err(),
            );
        }
    }
    // A logical view that no triples map reads is checked too
    // (RMLLVTC0008d); the errors of one that is read are reported once.
    for view in mapping.views() {
        match view::View::new(&mapping, view, None) {
            Ok(translated) => {
                errors.extend(translated.base_iri_conflict(&mapping, view))
            }
            Err(error) => errors.push(error),
        }
    }
    errors.extend(same_file_targets(&branches));
    // The normal form has no order, so errors and branches are sorted by
    // content to give the same result on every run.
    if !errors.is_empty() {
        errors.sort_by(|a, b| {
            (&a.origin, a.code, &a.message)
                .cmp(&(&b.origin, b.code, &b.message))
        });
        // The copies of one triples map report the same error once.
        errors.dedup();
        return Err(errors);
    }
    branches.sort_by_cached_key(|branch| format!("{branch:?}"));
    let mut plan = Plan::new();
    let default = TargetOp {
        default: true,
        description: None,
    };
    // Equal logical targets share one Target, which writes each quad once.
    let mut targets =
        vec![(default.clone(), plan.add(Operator::Target(default), vec![]))];
    for branch in branches {
        let mut routes = branch.targets.clone();
        if routes.is_empty() {
            routes.push(targets[0].0.clone());
        }
        let serializer = branch.add_to(&mut plan);
        for route in routes {
            let target = match targets.iter().find(|(op, _)| *op == route) {
                Some((_, node)) => *node,
                None => {
                    let node =
                        plan.add(Operator::Target(route.clone()), vec![]);
                    targets.push((route, node));
                    node
                }
            };
            plan.connect(serializer, target);
        }
    }
    Ok(plan)
}

/// An error for each file that two logical targets with different
/// descriptions write, since each would overwrite the other's output; a
/// Target's path is normalized, so one file has one spelling.
fn same_file_targets(branches: &[triples_map::Branch]) -> Vec<Error> {
    let mut files: Vec<(Root, &str, &TargetOp)> = Vec::new();
    let mut errors = Vec::new();
    for target in branches.iter().flat_map(|branch| &branch.targets) {
        let Some(TargetDescription {
            access: TargetAccess::File { path, root },
            ..
        }) = &target.description
        else {
            continue;
        };
        match files.iter().find(|(r, f, _)| r == root && *f == path) {
            Some((_, _, other)) if *other != target => errors.push(Error::new(
                ErrorKind::Mapping,
                "target",
                format!(
                    "two logical targets with different descriptions write \
                     {path}"
                ),
            )),
            Some(_) => {}
            None => files.push((*root, path, target)),
        }
    }
    errors
}
