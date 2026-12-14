//! The Targets of a logical target: where and how a triples map's quads are
//! written, besides the default Target.

use algemaploom_plan::{Root, TargetAccess, TargetDescription, TargetOp};
use oxigraph::model::vocab::rdf;
use oxigraph::model::{NamedOrBlankNodeRef, TermRef};

use crate::mapping::{as_node, string, Mapping};
use crate::source::{compression, rml_encoding, root, Failure};
use crate::{vocab, Error, ErrorKind};

/// The Target of the logical target `logical_target`: its target
/// description, a file path for now, with the description's encoding and
/// compression (RML-IO puts them on the `rml:Target`), and its
/// serialization, N-Quads by default.
pub fn target(
    mapping: &Mapping,
    logical_target: NamedOrBlankNodeRef<'_>,
) -> Result<TargetOp, Error> {
    let origin = mapping.origin(logical_target);
    let error = |kind, message: String| {
        Error::new(kind, "target", message).at(origin.clone())
    };
    describe(mapping, logical_target).map_err(|failure| {
        failure.into_error(
            &|message| error(ErrorKind::Unsupported, message),
            &|message| error(ErrorKind::Mapping, message),
        )
    })
}

fn describe(
    mapping: &Mapping,
    logical_target: NamedOrBlankNodeRef<'_>,
) -> Result<TargetOp, Failure> {
    mapping
        .only_known_properties(
            logical_target,
            &[vocab::TARGET, vocab::SERIALIZATION],
        )
        .map_err(Failure::Unsupported)?;
    let description = mapping
        .only_one(logical_target, vocab::TARGET)?
        .and_then(as_node)
        .ok_or_else(|| {
            Failure::Invalid("a logical target has a target".into())
        })?;
    let serialization =
        match mapping.only_one(logical_target, vocab::SERIALIZATION)? {
            None => vocab::N_QUADS,
            Some(TermRef::NamedNode(format))
                if vocab::RDF_SERIALIZATIONS.contains(&format) =>
            {
                format
            }
            Some(TermRef::NamedNode(other)) => {
                return Err(Failure::Unsupported(format!(
                    "the serialization {other}"
                )))
            }
            Some(other) => {
                return Err(Failure::Invalid(format!(
                    "the serialization {other} is not an IRI"
                )))
            }
        };
    let types = mapping.objects(description, rdf::TYPE);
    if !types.contains(&vocab::FILE_PATH.into()) {
        return Err(Failure::Unsupported(
            "a target description other than a file path".into(),
        ));
    }
    mapping
        .only_known_properties(
            description,
            &[
                vocab::PATH,
                vocab::ROOT,
                vocab::ENCODING,
                vocab::COMPRESSION,
            ],
        )
        .map_err(Failure::Unsupported)?;
    let path =
        string(mapping.only_one(description, vocab::PATH)?).ok_or_else(|| {
            Failure::Invalid("a file path target has a path".into())
        })?;
    let encoding = match mapping.only_one(description, vocab::ENCODING)? {
        Some(encoding) => Some(rml_encoding(encoding)?),
        None => None,
    }
    // UTF-8 is the default, so it is left out
    .filter(|encoding| encoding != "UTF-8");
    let path = normal_path(&path);
    let root = root(mapping, description)?;
    // a root means nothing for an absolute path, so one file is one Target
    let root = if path.starts_with('/') {
        Root::CurrentWorkingDirectory
    } else {
        root
    };
    Ok(TargetOp {
        default: false,
        description: Some(TargetDescription {
            access: TargetAccess::File { path, root },
            serialization: serialization.as_str().into(),
            encoding,
            compression: compression(mapping, description)?,
        }),
    })
}

/// A path without `.` segments, empty segments or a `..` that a segment
/// before it cancels, with `/` for `\`, so that two spellings of one file
/// are one path; a leading `/` and the `..` that climb above the start are
/// kept, and a path with nothing left is `.`.
fn normal_path(path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    for segment in path.split(['/', '\\']) {
        match segment {
            "" | "." => {}
            ".." if segments.last().is_some_and(|last| *last != "..") => {
                segments.pop();
            }
            _ => segments.push(segment),
        }
    }
    let joined = segments.join("/");
    if path.starts_with(['/', '\\']) {
        format!("/{joined}")
    } else if joined.is_empty() {
        ".".into()
    } else {
        joined
    }
}

#[cfg(test)]
mod tests {
    use super::normal_path;

    #[test]
    fn one_file_has_one_path() {
        assert_eq!(normal_path("./dump.nq"), "dump.nq");
        assert_eq!(normal_path("out/../dump.nq"), "dump.nq");
        assert_eq!(normal_path("out//dump.nq"), "out/dump.nq");
        assert_eq!(normal_path("../dump.nq"), "../dump.nq");
        assert_eq!(normal_path("/tmp/./dump.nq"), "/tmp/dump.nq");
        assert_eq!(normal_path("out\\.\\dump.nq"), "out/dump.nq");
        assert_eq!(normal_path("out/.."), ".");
    }
}
