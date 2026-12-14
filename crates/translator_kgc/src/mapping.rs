use std::collections::{HashMap, HashSet};

use normalizer::NormalForm;
use oxigraph::model::{
    BlankNode, Graph, NamedNode, NamedNodeRef, NamedOrBlankNodeRef, TermRef,
};

use crate::{vocab, Error, ErrorKind};

/// The normal form of a mapping, read by subject and predicate.
pub struct Mapping {
    graph: Graph,
    skolem: HashMap<BlankNode, NamedNode>,
}

impl Mapping {
    pub fn new(normal_form: NormalForm) -> Self {
        Self {
            graph: normal_form.normalized,
            skolem: normal_form.skolem,
        }
    }

    /// The normalized triples maps: the nodes with a predicate-object map.
    /// A triples map without one produces no triples.
    pub fn triples_maps(&self) -> Vec<NamedOrBlankNodeRef<'_>> {
        let mut seen = HashSet::new();
        self.graph
            .triples_for_predicate(vocab::PREDICATE_OBJECT_MAP)
            .map(|triple| triple.subject)
            .filter(|triples_map| seen.insert(*triples_map))
            .collect()
    }

    /// The triples maps without predicate-object map: the originals of the
    /// normalized ones, the parents of joins, and those that produce no
    /// triples of RML-Core.
    pub fn triples_maps_without_pom(&self) -> Vec<NamedOrBlankNodeRef<'_>> {
        let mut seen = HashSet::new();
        self.graph
            .triples_for_predicate(vocab::SUBJECT_MAP)
            .map(|triple| triple.subject)
            .filter(|triples_map| {
                self.object(*triples_map, vocab::PREDICATE_OBJECT_MAP)
                    .is_none()
                    && seen.insert(*triples_map)
            })
            .collect()
    }

    /// Whether `5-split-triples-maps` made copies of `triples_map`, each
    /// with one of its predicate-object maps.
    pub fn has_copies(&self, triples_map: NamedOrBlankNodeRef<'_>) -> bool {
        self.graph
            .subjects_for_predicate_object(vocab::NF_ORIGIN, triples_map)
            .any(|copy| {
                self.object(copy, vocab::PREDICATE_OBJECT_MAP).is_some()
            })
    }

    /// The objects of `subject` for `predicate`.
    pub fn objects<'a>(
        &'a self,
        subject: NamedOrBlankNodeRef<'a>,
        predicate: NamedNodeRef<'a>,
    ) -> Vec<TermRef<'a>> {
        self.graph
            .objects_for_subject_predicate(subject, predicate)
            .collect()
    }

    /// The object of `subject` for `predicate`, if it has one.
    pub fn object<'a>(
        &'a self,
        subject: NamedOrBlankNodeRef<'a>,
        predicate: NamedNodeRef<'a>,
    ) -> Option<TermRef<'a>> {
        self.graph.object_for_subject_predicate(subject, predicate)
    }

    /// The object of `subject` for a `predicate` that RML allows once, if it
    /// has one; a second object is a mapping error, since the normal form
    /// has no order that would pick one.
    pub fn only_one<'a>(
        &'a self,
        subject: NamedOrBlankNodeRef<'a>,
        predicate: NamedNodeRef<'a>,
    ) -> Result<Option<TermRef<'a>>, Error> {
        let mut objects =
            self.graph.objects_for_subject_predicate(subject, predicate);
        let first = objects.next();
        if objects.next().is_some() {
            return Err(Error::new(
                ErrorKind::Mapping,
                "repeated-property",
                format!("{predicate} is given once"),
            )
            .at(self.origin(subject)));
        }
        Ok(first)
    }

    /// The object of `subject` for `predicate` as a node.
    pub fn node<'a>(
        &'a self,
        subject: NamedOrBlankNodeRef<'a>,
        predicate: NamedNodeRef<'a>,
    ) -> Option<NamedOrBlankNodeRef<'a>> {
        self.object(subject, predicate).and_then(as_node)
    }

    /// The predicates of `subject`.
    pub fn predicates<'a>(
        &'a self,
        subject: NamedOrBlankNodeRef<'a>,
    ) -> Vec<NamedNodeRef<'a>> {
        self.graph
            .triples_for_subject(subject)
            .map(|triple| triple.predicate)
            .collect()
    }

    /// Fails on an RML property of `node` that the translator doesn't read,
    /// so that none is dropped silently, naming each such property in order.
    /// Properties of other vocabularies, such as `rdfs:comment`, are
    /// annotations.
    pub fn only_known_properties(
        &self,
        node: NamedOrBlankNodeRef<'_>,
        known: &[NamedNodeRef<'_>],
    ) -> Result<(), String> {
        self.only_known_properties_in(node, vocab::RML, known)
    }

    /// Fails on a property of `node` in `namespace` that the translator
    /// doesn't read, as [`Self::only_known_properties`] does for RML.
    pub fn only_known_properties_in(
        &self,
        node: NamedOrBlankNodeRef<'_>,
        namespace: &str,
        known: &[NamedNodeRef<'_>],
    ) -> Result<(), String> {
        let mut unknown: Vec<String> = self
            .predicates(node)
            .into_iter()
            .filter(|p| p.as_str().starts_with(namespace) && !known.contains(p))
            .map(|p| p.to_string())
            .collect();
        unknown.sort();
        unknown.dedup();
        match unknown.as_slice() {
            [] => Ok(()),
            [property] => {
                Err(format!("the property {property} is not translated yet"))
            }
            _ => Err(format!(
                "the properties {} are not translated yet",
                unknown.join(", ")
            )),
        }
    }

    /// The logical views, each once.
    pub fn views(&self) -> Vec<NamedOrBlankNodeRef<'_>> {
        let mut seen = HashSet::new();
        self.graph
            .triples_for_predicate(vocab::VIEW_ON)
            .map(|triple| triple.subject)
            .filter(|view| seen.insert(*view))
            .collect()
    }

    /// The node of the original mapping document that `node` stands for: the
    /// node itself, its `nf:origin` if a rule created it, and a skolem IRI
    /// for a blank node.
    pub fn origin(&self, node: NamedOrBlankNodeRef<'_>) -> String {
        match self.node(node, vocab::NF_ORIGIN) {
            Some(origin) => self.origin(origin),
            None => match node {
                NamedOrBlankNodeRef::NamedNode(iri) => iri.as_str().into(),
                NamedOrBlankNodeRef::BlankNode(blank) => {
                    self.skolem.get(&blank.into_owned()).map_or_else(
                        || blank.to_string(),
                        |iri| iri.as_str().into(),
                    )
                }
            },
        }
    }
}

/// A term as a node, if it is an IRI or a blank node.
pub fn as_node(term: TermRef<'_>) -> Option<NamedOrBlankNodeRef<'_>> {
    match term {
        TermRef::NamedNode(iri) => Some(iri.into()),
        TermRef::BlankNode(blank) => Some(blank.into()),
        _ => None,
    }
}

/// The value of a literal.
pub fn string(term: Option<TermRef<'_>>) -> Option<String> {
    match term {
        Some(TermRef::Literal(literal)) => Some(literal.value().into()),
        _ => None,
    }
}

/// The value of a literal or the string of an IRI.
pub fn text(term: Option<TermRef<'_>>) -> Option<String> {
    match term {
        Some(TermRef::NamedNode(iri)) => Some(iri.as_str().into()),
        other => string(other),
    }
}
