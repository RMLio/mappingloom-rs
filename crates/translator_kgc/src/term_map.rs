//! Algorithm 3: the expression of a term map, extended to RML-KGC with
//! structured templates with the encoding of their term type,
//! natural literals,
//! datatype and language maps,
//! every term type of RML-KGC,
//! fresh blank nodes,
//! function executions and conditions (RML-FNML),
//! and gather maps (RML-CC).

use std::collections::BTreeMap;

use algemaploom_plan::{
    CollectionKind, Encoding, Expression, Parameter, Piece, Strategy, Term,
};
use oxigraph::model::vocab::{rdf, xsd};
use oxigraph::model::{
    NamedNodeRef, NamedOrBlankNode, NamedOrBlankNodeRef, TermRef,
};

use crate::mapping::{as_node, string, Mapping};
use crate::{vocab, Error, ErrorKind};

/// The position of a term map, which decides the terms it may give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Subject,
    Predicate,
    Object,
    Graph,
    Datatype,
    Language,
    /// A child or parent map of a join condition, whose values a Join
    /// compares as SPARQL's `=` does.
    Key,
    /// An input value map or a condition, whose values a function takes.
    Input,
}

/// What the term maps of one triples map share: the base IRI, the
/// attributes of their queries, which become the fields of the Iterate
/// (Algorithm 2), their logical targets, and the gather maps' members that
/// join another source. Every attribute starts with `prefix`, so that the
/// parent side of a join has attributes of its own.
pub struct Context {
    /// The origin of the triples map whose term maps the context reads,
    /// which with a term map's origin identifies its fresh blank nodes and
    /// unnamed heads: each triples map has its own, also where two share a
    /// term map.
    pub triples_map: String,
    pub base_iri: Option<String>,
    pub prefix: &'static str,
    /// Each query with its attribute.
    pub queries: BTreeMap<String, String>,
    /// The logical targets of the term maps, each once.
    pub targets: Vec<NamedOrBlankNode>,
    /// The attributes of the iteration index, which identifies a fresh
    /// blank node: `#`, and the index of each field of a logical view.
    pub index: Vec<String>,
    /// The referencing object maps among the members of gather maps,
    /// which a Nest Join gives their parent subjects.
    pub nests: Vec<NestMember>,
    /// Whether a term map or a function input has a reference or a
    /// template, which needs a logical source (rml-core RMLTC0032b).
    pub reads_iteration: bool,
    /// Whether an IRI takes the context's base IRI.
    pub reads_base_iri: bool,
}

/// A referencing object map as a member of a gather map: the member, its
/// parent triples map, and the attribute that its Nest Join binds to the
/// parent subjects of its matches, which the member reads.
pub struct NestMember {
    pub member: NamedOrBlankNode,
    pub parent: NamedOrBlankNode,
    pub attribute: String,
}

impl Context {
    /// The context of the term maps of `triples_map`, whose attributes take
    /// `prefix`.
    pub fn new(
        mapping: &Mapping,
        triples_map: NamedOrBlankNodeRef<'_>,
        prefix: &'static str,
    ) -> Result<Self, Error> {
        Ok(Self {
            triples_map: mapping.origin(triples_map),
            base_iri: base_iri(mapping, triples_map)?,
            prefix,
            queries: BTreeMap::new(),
            targets: Vec::new(),
            index: vec![format!("{prefix}#")],
            nests: Vec::new(),
            reads_iteration: false,
            reads_base_iri: false,
        })
    }

    fn attribute(&mut self, query: &str) -> String {
        let prefix = self.prefix;
        self.queries
            .entry(query.to_string())
            .or_insert_with(|| format!("{prefix}q:{query}"))
            .clone()
    }
}

/// The RML properties of a subject map that the translator reads, the last
/// its graph maps, which a subject map keeps only in a triples map without
/// predicate-object maps, which reads them itself.
const SUBJECT_KNOWN: &[NamedNodeRef<'static>] = &[
    vocab::CONSTANT,
    vocab::REFERENCE,
    vocab::TEMPLATE,
    vocab::TERM_TYPE,
    vocab::DATATYPE_MAP,
    vocab::LANGUAGE_MAP,
    vocab::LOGICAL_TARGET,
    vocab::FUNCTION_EXECUTION,
    vocab::RETURN_MAP,
    vocab::CONDITION,
    vocab::GATHER,
    vocab::GATHER_AS,
    vocab::STRATEGY,
    vocab::ALLOW_EMPTY_LIST_AND_CONTAINER,
    vocab::GRAPH_MAP,
];

/// The RML properties of a term map that the translator reads; any other is
/// reported unsupported, so that none is dropped silently.
const KNOWN: &[NamedNodeRef<'static>] = match SUBJECT_KNOWN.split_last() {
    Some((_, known)) => known,
    None => &[],
};

/// The properties of a gather map besides its members.
const GATHER_OPTIONS: [NamedNodeRef<'static>; 3] = [
    vocab::GATHER_AS,
    vocab::STRATEGY,
    vocab::ALLOW_EMPTY_LIST_AND_CONTAINER,
];

/// The term types that give an IRI.
const IRI_TYPES: [NamedNodeRef<'static>; 4] =
    [vocab::IRI, vocab::URI, vocab::UNSAFE_IRI, vocab::UNSAFE_URI];

/// The term types that give an IRI or a blank node.
const NODE_TYPES: [NamedNodeRef<'static>; 5] = [
    vocab::IRI,
    vocab::URI,
    vocab::UNSAFE_IRI,
    vocab::UNSAFE_URI,
    vocab::BLANK_NODE,
];

/// The term types of RML-KGC.
const TERM_TYPES: [NamedNodeRef<'static>; 6] = [
    vocab::IRI,
    vocab::URI,
    vocab::UNSAFE_IRI,
    vocab::UNSAFE_URI,
    vocab::BLANK_NODE,
    vocab::LITERAL,
];

/// The expression of the term map `map` in position `role`. An inlined
/// parent subject map (`same-source-joins`) takes its parent's base IRI,
/// also in its function inputs and conditions.
pub fn expression(
    mapping: &Mapping,
    map: NamedOrBlankNodeRef<'_>,
    role: Role,
    context: &mut Context,
) -> Result<Expression, Error> {
    let Some(parent) = mapping.node(map, vocab::NF_PARENT_TRIPLES_MAP) else {
        return term_map(mapping, map, role, context);
    };
    let base = base_iri(mapping, parent)?;
    let saved = (
        std::mem::replace(&mut context.base_iri, base),
        context.reads_base_iri,
    );
    let expression = term_map(mapping, map, role, context);
    (context.base_iri, context.reads_base_iri) = saved;
    expression
}

/// The expression of the term map `map`, with the base IRI of `context`.
fn term_map(
    mapping: &Mapping,
    map: NamedOrBlankNodeRef<'_>,
    role: Role,
    context: &mut Context,
) -> Result<Expression, Error> {
    let error = |kind, code, message: String| {
        Error::new(kind, code, message).at(mapping.origin(map))
    };
    let mapping_error =
        |code, message: String| error(ErrorKind::Mapping, code, message);
    // `1-classes` turns each IRI class of a subject map into a
    // predicate-object map.
    if let Some(class) = mapping.object(map, vocab::CLASS) {
        return Err(mapping_error(
            "class",
            format!("only a subject map has classes, which are IRIs: {class}"),
        ));
    }
    let known = if role == Role::Subject {
        SUBJECT_KNOWN
    } else {
        KNOWN
    };
    mapping
        .only_known_properties(map, known)
        .map_err(|message| error(ErrorKind::Unsupported, "feature", message))?;
    for target in mapping.objects(map, vocab::LOGICAL_TARGET) {
        // a join condition's maps are expression maps, which have no target
        let target =
            as_node(target)
                .filter(|_| role != Role::Key)
                .ok_or_else(|| {
                    mapping_error(
                        "logical-target",
                        "only a term map has a logical target, which is a node"
                            .into(),
                    )
                })?;
        if !context.targets.iter().any(|known| known.as_ref() == target) {
            context.targets.push(target.into_owned());
        }
    }
    let value = match mapping.object(map, vocab::GATHER) {
        Some(members) => gather(mapping, map, members, role, context)?,
        None if GATHER_OPTIONS
            .iter()
            .any(|property| mapping.object(map, *property).is_some()) =>
        {
            return Err(mapping_error(
                "gather",
                "only a gather map has rml:gatherAs, rml:strategy or \
                 rml:allowEmptyListAndContainer"
                    .into(),
            ))
        }
        None => value(mapping, map, role, context)?,
    };
    Ok(guard(conditions(mapping, map, context)?, value))
}

/// The expressions of the conditions of `map`.
pub(crate) fn conditions(
    mapping: &Mapping,
    map: NamedOrBlankNodeRef<'_>,
    context: &mut Context,
) -> Result<Vec<Expression>, Error> {
    mapping
        .objects(map, vocab::CONDITION)
        .into_iter()
        .map(|condition| {
            let condition = as_node(condition).ok_or_else(|| {
                Error::new(
                    ErrorKind::Mapping,
                    "condition",
                    "a condition is a node".into(),
                )
                .at(mapping.origin(map))
            })?;
            expression(mapping, condition, Role::Input, context)
        })
        .collect()
}

/// `value` under `conditions`: it keeps its values once per true condition
/// value (fnml IF), and several conditions nest, so a value needs every
/// condition to hold.
pub(crate) fn guard(
    conditions: Vec<Expression>,
    value: Expression,
) -> Expression {
    conditions
        .into_iter()
        .fold(value, |value, condition| Expression::If {
            condition: Box::new(condition),
            value: Box::new(value),
        })
}

/// The expression of a term map without its condition.
fn value(
    mapping: &Mapping,
    map: NamedOrBlankNodeRef<'_>,
    role: Role,
    context: &mut Context,
) -> Result<Expression, Error> {
    let mapping_error = |code, message: String| {
        Error::new(ErrorKind::Mapping, code, message).at(mapping.origin(map))
    };
    let mut values = [
        vocab::CONSTANT,
        vocab::REFERENCE,
        vocab::TEMPLATE,
        vocab::FUNCTION_EXECUTION,
    ]
    .into_iter()
    .flat_map(|property| {
        mapping
            .objects(map, property)
            .into_iter()
            .map(move |value| (property, value))
    });
    let value = values.next();
    if values.next().is_some() {
        return Err(mapping_error(
            "expressions",
            "a term map has one constant, reference, template or function \
             execution"
                .into(),
        ));
    }
    let function_valued = matches!(
        value,
        Some((property, _)) if property == vocab::FUNCTION_EXECUTION
    );
    if !function_valued && mapping.object(map, vocab::RETURN_MAP).is_some() {
        return Err(mapping_error(
            "function",
            "only a function-valued term map has a return map".into(),
        ));
    }
    let term_type = term_type(mapping, map, role, value)?;

    // An inlined parent subject map (`same-source-joins`) takes its parent's
    // fresh blank nodes.
    let parent = mapping.node(map, vocab::NF_PARENT_TRIPLES_MAP);
    if let Some(parent) = parent {
        check_parent(mapping, map, parent)?;
    }
    let (property, value) = match value {
        Some((property, constant)) if property == vocab::CONSTANT => {
            let term = constant_term(constant, role).map_err(|message| {
                mapping_error("invalid-constant", message)
            })?;
            let constant = Expression::Constant { term };
            // A constant string takes its language or datatype map, as a
            // reference does (`term_type` allows it in an object map only).
            let maps = mapping.object(map, vocab::DATATYPE_MAP).is_some()
                || mapping.object(map, vocab::LANGUAGE_MAP).is_some();
            return if maps {
                literal(mapping, map, constant, context)
            } else {
                Ok(constant)
            };
        }
        Some(value) => {
            // A function execution reads the iteration through its inputs.
            context.reads_iteration |= value.0 != vocab::FUNCTION_EXECUTION;
            value
        }
        None if term_type == Some(vocab::BLANK_NODE) => {
            let key = match parent {
                Some(parent) => fresh_key(
                    &mapping.origin(parent),
                    &mapping.origin(
                        mapping.node(parent, vocab::SUBJECT_MAP).unwrap_or(map),
                    ),
                ),
                None => fresh_key(&context.triples_map, &mapping.origin(map)),
            };
            return Ok(Expression::FreshBlankNode {
                key,
                index: context.index.clone(),
            });
        }
        None => {
            return Err(mapping_error(
                "no-expression",
                "a term map needs a constant, a reference, a template or a \
                 function execution"
                    .into(),
            ))
        }
    };

    // A reference, a template or a function execution, which the term type
    // turns into terms.
    let is_reference = property == vocab::REFERENCE;
    let code = if is_reference {
        "invalid-reference"
    } else {
        "invalid-template"
    };
    let text = |value: TermRef<'_>, code| {
        string(Some(value))
            .ok_or_else(|| mapping_error(code, format!("{value} is no string")))
    };
    let inner = Box::new(if property == vocab::FUNCTION_EXECUTION {
        function(mapping, map, value, context)?
    } else if is_reference {
        Expression::Reference {
            attribute: context.attribute(&text(value, code)?),
        }
    } else {
        let pieces = parse_template(&text(value, code)?)
            .map_err(|message| mapping_error(code, message))?
            .into_iter()
            .map(|piece| match piece {
                Piece::Attribute(query) => {
                    Piece::Attribute(context.attribute(&query))
                }
                text => text,
            })
            .collect();
        let encoding = match term_type {
            Some(t) if t == vocab::IRI => Encoding::IriSafe,
            Some(t) if t == vocab::URI => Encoding::UriSafe,
            _ => Encoding::None,
        };
        Expression::Template { pieces, encoding }
    });
    Ok(match term_type {
        // A language map gives tags, a join key the values it compares, and
        // an input the values a function takes.
        None => *inner,
        Some(t) if t == vocab::BLANK_NODE => Expression::BlankNode { inner },
        Some(t) if t == vocab::LITERAL => {
            literal(mapping, map, *inner, context)?
        }
        Some(t) => {
            context.reads_base_iri = true;
            let base = context.base_iri.clone();
            if t == vocab::URI || t == vocab::UNSAFE_URI {
                Expression::Uri { inner, base }
            } else {
                Expression::Iri { inner, base }
            }
        }
    })
}

/// The Gather of the gather map `map` (RML-CC): its kind, its strategy
/// (`rml:append` by default), whether it allows an empty collection (not by
/// default), its head, and its members in order. The head is the gather
/// map's own expression in its term type, a named collection; without one,
/// the term type is BlankNode and each gather value gets a fresh blank node,
/// identified as a fresh blank node of the gather map is. A member reads as
/// an object map; a referencing object map that a Nest Join gives its
/// parent subjects is read from the Nest Join's attribute.
fn gather(
    mapping: &Mapping,
    map: NamedOrBlankNodeRef<'_>,
    members: TermRef<'_>,
    role: Role,
    context: &mut Context,
) -> Result<Expression, Error> {
    let error = |kind, code, message: String| {
        Error::new(kind, code, message).at(mapping.origin(map))
    };
    let gather_error =
        |message: &str| error(ErrorKind::Mapping, "gather", message.into());
    // RML-CC names gather maps as subject, predicate and object maps; a
    // collection is no graph name.
    if role == Role::Graph {
        return Err(error(
            ErrorKind::Mapping,
            "invalid-term-type",
            "a gather map is no graph map".into(),
        ));
    }
    if !matches!(role, Role::Subject | Role::Predicate | Role::Object) {
        return Err(error(
            ErrorKind::Unsupported,
            "feature",
            format!("a gather map as a {role:?} map is not translated"),
        ));
    }
    if mapping.objects(map, vocab::GATHER).len() > 1 {
        return Err(gather_error("a gather map has one rml:gather"));
    }
    let kind = match mapping.objects(map, vocab::GATHER_AS).as_slice() {
        [TermRef::NamedNode(kind)] if *kind == vocab::RDF_LIST => {
            CollectionKind::List
        }
        [TermRef::NamedNode(kind)] if *kind == vocab::RDF_BAG => {
            CollectionKind::Bag
        }
        [TermRef::NamedNode(kind)] if *kind == vocab::RDF_SEQ => {
            CollectionKind::Seq
        }
        [TermRef::NamedNode(kind)] if *kind == vocab::RDF_ALT => {
            CollectionKind::Alt
        }
        _ => {
            return Err(gather_error(
                "a gather map has one rml:gatherAs: rdf:List, rdf:Bag, \
                 rdf:Seq or rdf:Alt",
            ))
        }
    };
    let strategy = match mapping.objects(map, vocab::STRATEGY).as_slice() {
        [] => Strategy::Append,
        [TermRef::NamedNode(s)] if *s == vocab::APPEND => Strategy::Append,
        [TermRef::NamedNode(s)] if *s == vocab::CARTESIAN_PRODUCT => {
            Strategy::CartesianProduct
        }
        _ => {
            return Err(gather_error(
                "a gather map has at most one rml:strategy: rml:append or \
                 rml:cartesianProduct",
            ))
        }
    };
    let allow_empty = match mapping
        .objects(map, vocab::ALLOW_EMPTY_LIST_AND_CONTAINER)
        .as_slice()
    {
        [] => false,
        [TermRef::Literal(literal)] if literal.datatype() == xsd::BOOLEAN => {
            matches!(literal.value(), "true" | "1")
        }
        _ => {
            return Err(gather_error(
                "a gather map has at most one \
                 rml:allowEmptyListAndContainer, a boolean",
            ))
        }
    };
    // A head is a collection or container node.
    let literal = mapping.only_one(map, vocab::TERM_TYPE)?
        == Some(vocab::LITERAL.into())
        || matches!(
            mapping.object(map, vocab::CONSTANT),
            Some(TermRef::Literal(_))
        );
    if literal {
        return Err(error(
            ErrorKind::Mapping,
            "invalid-term-type",
            "a gather map gives an IRI or a blank node".into(),
        ));
    }
    let named = [
        vocab::CONSTANT,
        vocab::REFERENCE,
        vocab::TEMPLATE,
        vocab::FUNCTION_EXECUTION,
    ]
    .iter()
    .any(|property| mapping.object(map, *property).is_some());
    let head = if named {
        Some(Box::new(value(mapping, map, role, context)?))
    } else {
        // The fresh blank node of an unnamed head is checked as any other.
        value(mapping, map, role, context)?;
        None
    };
    let list = member_list(mapping, members)
        .map_err(|message| gather_error(&message))?;
    let mut expressions = Vec::new();
    for member in list {
        expressions.push(
            match mapping.only_one(member, vocab::PARENT_TRIPLES_MAP)? {
                Some(parent) => {
                    let parent = as_node(parent).ok_or_else(|| {
                        Error::new(
                            ErrorKind::Mapping,
                            "parent-triples-map",
                            "a parent triples map is a node".into(),
                        )
                        .at(mapping.origin(member))
                    })?;
                    let attribute = format!(
                        "{}nest:{}",
                        context.prefix,
                        context.nests.len()
                    );
                    context.nests.push(NestMember {
                        member: member.into_owned(),
                        parent: parent.into_owned(),
                        attribute: attribute.clone(),
                    });
                    Expression::Reference { attribute }
                }
                None => expression(mapping, member, Role::Object, context)?,
            },
        );
    }
    Ok(Expression::Gather {
        kind,
        strategy,
        allow_empty,
        head,
        key: fresh_key(&context.triples_map, &mapping.origin(map)),
        index: context.index.clone(),
        members: expressions,
    })
}

/// The key of the fresh blank nodes or unnamed heads of the term map with
/// origin `map` in the triples map with origin `triples_map`.
fn fresh_key(triples_map: &str, map: &str) -> String {
    format!("{triples_map} {map}")
}

/// The members of a gather map: the nodes of its RDF list, which is not
/// empty.
fn member_list<'a>(
    mapping: &'a Mapping,
    list: TermRef<'a>,
) -> Result<Vec<NamedOrBlankNodeRef<'a>>, String> {
    let mut members = Vec::new();
    let mut cell = list;
    let mut cells = Vec::new();
    while cell != rdf::NIL.into() {
        let malformed = || "rml:gather is an RDF list of term maps".to_string();
        let node = as_node(cell).filter(|node| !cells.contains(node));
        let node = node.ok_or_else(malformed)?;
        cells.push(node);
        let (first, rest) = match (
            mapping.objects(node, rdf::FIRST).as_slice(),
            mapping.objects(node, rdf::REST).as_slice(),
        ) {
            ([first], [rest]) => (*first, *rest),
            _ => return Err(malformed()),
        };
        members.push(as_node(first).ok_or_else(malformed)?);
        cell = rest;
    }
    if members.is_empty() {
        return Err("a gather map has at least one member".into());
    }
    Ok(members)
}

/// An unsupported error if the subject map of `parent`, the parent triples
/// map of the referencing object map `map`, is a gather map:
/// a join with a gather map is not translated.
pub fn check_parent(
    mapping: &Mapping,
    map: NamedOrBlankNodeRef<'_>,
    parent: NamedOrBlankNodeRef<'_>,
) -> Result<(), Error> {
    let gathers = mapping
        .objects(parent, vocab::SUBJECT_MAP)
        .into_iter()
        .filter_map(as_node)
        .any(|subject_map| {
            mapping.object(subject_map, vocab::GATHER).is_some()
        });
    if gathers {
        return Err(Error::new(
            ErrorKind::Unsupported,
            "feature",
            "a referencing object map whose parent's subject map is a \
             gather map is not translated"
                .into(),
        )
        .at(mapping.origin(map)));
    }
    Ok(())
}

/// The term type of a term map, checked against its position, its constant
/// and its datatype and language maps.
fn term_type<'a>(
    mapping: &'a Mapping,
    map: NamedOrBlankNodeRef<'a>,
    role: Role,
    value: Option<(NamedNodeRef<'_>, TermRef<'_>)>,
) -> Result<Option<NamedNodeRef<'a>>, Error> {
    let error = |code, message: String| {
        Error::new(ErrorKind::Mapping, code, message).at(mapping.origin(map))
    };
    let invalid = |message: String| error("invalid-term-type", message);
    // The normalizer gives a map the default term type of each of its
    // positions, so a map shared by positions with different defaults has two.
    let term_type = match mapping.only_one(map, vocab::TERM_TYPE).map_err(|_| {
        error(
            "repeated-property",
            "a term map has one term type; a term map shared by positions \
             with different default term types needs an rml:termType"
                .into(),
        )
    })? {
        None => None,
        Some(TermRef::NamedNode(t)) if TERM_TYPES.contains(&t) => Some(t),
        Some(other) => return Err(invalid(format!("{other} is no term type"))),
    };
    let allowed: &[_] = match role {
        Role::Subject | Role::Graph => &NODE_TYPES,
        Role::Predicate | Role::Datatype => &IRI_TYPES,
        Role::Object => &TERM_TYPES,
        Role::Input => &TERM_TYPES,
        Role::Language | Role::Key => &[],
    };
    if let Some(t) = term_type.filter(|t| !allowed.contains(t)) {
        return Err(invalid(format!(
            "a {role:?} map can't have term type {t}"
        )));
    }
    let constant = value
        .filter(|(property, _)| *property == vocab::CONSTANT)
        .map(|(_, constant)| constant);
    match (constant, term_type) {
        (Some(_), Some(t)) if t == vocab::BLANK_NODE => {
            return Err(error(
                "constant-blank-node",
                "a constant term map can't have term type BlankNode".into(),
            ))
        }
        (Some(TermRef::NamedNode(_)), Some(t)) if !IRI_TYPES.contains(&t) => {
            return Err(invalid(format!("an IRI constant can't be a {t}")))
        }
        (Some(TermRef::Literal(_)), Some(t)) if t != vocab::LITERAL => {
            return Err(invalid(format!("a literal constant can't be a {t}")))
        }
        (None, None)
            if !matches!(role, Role::Language | Role::Key | Role::Input) =>
        {
            return Err(invalid(format!("a {role:?} map needs a term type")))
        }
        _ => {}
    }
    let datatype = mapping.only_one(map, vocab::DATATYPE_MAP)?.is_some();
    let language = mapping.only_one(map, vocab::LANGUAGE_MAP)?.is_some();
    if datatype && language {
        return Err(error(
            "datatype-and-language",
            "a term map can't have both a datatype and a language map".into(),
        ));
    }
    // An object map's constant string takes its maps (rml-core RMLTC0032a).
    let string_constant = role == Role::Object
        && matches!(constant, Some(TermRef::Literal(literal))
            if literal.language().is_none() && literal.datatype() == xsd::STRING);
    if (datatype || language)
        && term_type != Some(vocab::LITERAL)
        && !string_constant
    {
        return Err(error(
            "datatype-or-language-without-literal",
            "only a term map with term type Literal or an object map's \
             constant string has a datatype or language map"
                .into(),
        ));
    }
    Ok(term_type)
}

/// The literals of `inner`, with the datatype and language maps of `map`.
fn literal(
    mapping: &Mapping,
    map: NamedOrBlankNodeRef<'_>,
    inner: Expression,
    context: &mut Context,
) -> Result<Expression, Error> {
    let mut sub_map = |property, role| {
        mapping
            .node(map, property)
            .map(|map| expression(mapping, map, role, context))
            .transpose()
            .map(|expression| expression.map(Box::new))
    };
    Ok(Expression::Literal {
        inner: Box::new(inner),
        datatype: sub_map(vocab::DATATYPE_MAP, Role::Datatype)?,
        language: sub_map(vocab::LANGUAGE_MAP, Role::Language)?,
    })
}

/// The term of a constant in position `role`, or why it can't stand there.
pub(crate) fn constant_term(
    constant: TermRef<'_>,
    role: Role,
) -> Result<Term, String> {
    match (constant, role) {
        (TermRef::NamedNode(iri), Role::Language) => {
            Err(format!("the language tag {iri} is an IRI"))
        }
        (TermRef::NamedNode(iri), _) => Ok(Term::Iri {
            iri: iri.as_str().into(),
        }),
        (TermRef::Literal(literal), Role::Language) => {
            oxilangtag::LanguageTag::parse(literal.value()).map_err(|err| {
                format!("{} is no language tag: {err}", literal.value())
            })?;
            Ok(Term::Literal {
                literal: literal.value().into(),
                datatype: None,
                language: None,
            })
        }
        (TermRef::Literal(literal), Role::Object | Role::Key | Role::Input) => {
            Ok(Term::Literal {
                literal: literal.value().into(),
                datatype: (literal.language().is_none()
                    && literal.datatype() != xsd::STRING)
                    .then(|| literal.datatype().as_str().into()),
                language: literal.language().map(str::to_string),
            })
        }
        (TermRef::Literal(literal), _) => Err(format!(
            "the literal {literal} can't be a {role:?} constant"
        )),
        (other, _) => Err(format!("{other} can't be a constant")),
    }
}

/// The call of the function execution `execution` of the term map `map`
/// (RML-FNML): its function, its return and each parameter are constants,
/// and each input's value map is an expression of its own.
pub(crate) fn function(
    mapping: &Mapping,
    map: NamedOrBlankNodeRef<'_>,
    execution: TermRef<'_>,
    context: &mut Context,
) -> Result<Expression, Error> {
    let error = |kind, origin: String, message: String| {
        Error::new(kind, "function", message).at(origin)
    };
    let execution = as_node(execution).ok_or_else(|| {
        error(
            ErrorKind::Mapping,
            mapping.origin(map),
            "a function execution is a node".into(),
        )
    })?;
    mapping
        .only_known_properties(execution, &[vocab::FUNCTION_MAP, vocab::INPUT])
        .map_err(|message| {
            error(ErrorKind::Unsupported, mapping.origin(execution), message)
        })?;
    // The function, return and parameter maps are constant IRIs; the spec
    // leaves other ones open.
    let constant = |node: Option<NamedOrBlankNodeRef<'_>>,
                    holder: NamedOrBlankNodeRef<'_>,
                    what: &str| {
        let node = node.ok_or_else(|| {
            error(
                ErrorKind::Mapping,
                mapping.origin(holder),
                format!("{what} is missing"),
            )
        })?;
        // it gives no term of a triple
        if mapping.object(node, vocab::LOGICAL_TARGET).is_some() {
            return Err(Error::new(
                ErrorKind::Mapping,
                "logical-target",
                format!("a {what} has no logical target"),
            )
            .at(mapping.origin(node)));
        }
        mapping
            .only_known_properties(node, &[vocab::CONSTANT])
            .map_err(|_| {
                error(
                    ErrorKind::Unsupported,
                    mapping.origin(node),
                    format!("a {what} that is not a constant"),
                )
            })?;
        match mapping.object(node, vocab::CONSTANT) {
            Some(TermRef::NamedNode(iri)) => Ok(iri.as_str().to_string()),
            _ => Err(error(
                ErrorKind::Mapping,
                mapping.origin(node),
                format!("the {what} is an IRI"),
            )),
        }
    };
    let function = constant(
        at_most_one(mapping, execution, vocab::FUNCTION_MAP, "function map")?,
        execution,
        "function map",
    )?;
    let output =
        match at_most_one(mapping, map, vocab::RETURN_MAP, "return map")? {
            Some(output) => Some(constant(Some(output), map, "return map")?),
            None => None,
        };
    let mut parameters = Vec::new();
    for input in mapping.objects(execution, vocab::INPUT) {
        let input = as_node(input).ok_or_else(|| {
            error(
                ErrorKind::Mapping,
                mapping.origin(execution),
                "an input is a node".into(),
            )
        })?;
        mapping
            .only_known_properties(
                input,
                &[vocab::PARAMETER_MAP, vocab::INPUT_VALUE_MAP],
            )
            .map_err(|message| {
                error(ErrorKind::Unsupported, mapping.origin(input), message)
            })?;
        let parameter = constant(
            at_most_one(mapping, input, vocab::PARAMETER_MAP, "parameter map")?,
            input,
            "parameter map",
        )?;
        let value_map = at_most_one(
            mapping,
            input,
            vocab::INPUT_VALUE_MAP,
            "input value map",
        )?
        .ok_or_else(|| {
            error(
                ErrorKind::Mapping,
                mapping.origin(input),
                "an input has an input value map".into(),
            )
        })?;
        let value = expression(mapping, value_map, Role::Input, context)?;
        parameters.push(Parameter { parameter, value });
    }
    // The normal form has no order.
    parameters.sort_by_cached_key(|parameter| format!("{parameter:?}"));
    Ok(Expression::Function {
        function,
        output,
        parameters,
    })
}

/// The one map of `holder` for `property`, if any, in a function
/// execution.
fn at_most_one<'a>(
    mapping: &'a Mapping,
    holder: NamedOrBlankNodeRef<'a>,
    property: NamedNodeRef<'a>,
    what: &str,
) -> Result<Option<NamedOrBlankNodeRef<'a>>, Error> {
    mapping
        .only_one(holder, property)?
        .map(|one| {
            as_node(one).ok_or_else(|| {
                Error::new(
                    ErrorKind::Mapping,
                    "function",
                    format!("a {what} is a node"),
                )
                .at(mapping.origin(holder))
            })
        })
        .transpose()
}

/// The base IRI of a triples map: its `rml:baseIRI`, an IRI, which the
/// normalizer gives every triples map when there is a processor's base IRI.
pub fn base_iri(
    mapping: &Mapping,
    triples_map: NamedOrBlankNodeRef<'_>,
) -> Result<Option<String>, Error> {
    match mapping.only_one(triples_map, vocab::BASE_IRI)? {
        None => Ok(None),
        Some(TermRef::NamedNode(iri)) => Ok(Some(iri.as_str().into())),
        Some(other) => Err(Error::new(
            ErrorKind::Mapping,
            "base-iri",
            format!("the base IRI {other} is no IRI"),
        )
        .at(mapping.origin(triples_map))),
    }
}

/// Splits a template into text and the queries of its braces (core
/// `expressions.md:37-41`): `\{`, `\}` and `\\` stand for the character
/// itself; any other backslash, an unmatched brace or an empty query makes
/// the template invalid. `translator_new_rml` splits templates on its own,
/// accepting any escape, and goes with that translator (3.7).
pub fn parse_template(template: &str) -> Result<Vec<Piece>, String> {
    let mut pieces = Vec::new();
    let mut current = String::new();
    let mut in_query = false;
    let mut chars = template.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some(escaped @ ('{' | '}' | '\\')) => current.push(escaped),
                _ => return Err(format!("invalid escape in {template}")),
            },
            '{' if !in_query => {
                if !current.is_empty() {
                    pieces.push(Piece::Text(std::mem::take(&mut current)));
                }
                in_query = true;
            }
            '}' if in_query => {
                if current.is_empty() {
                    return Err(format!("empty reference in {template}"));
                }
                pieces.push(Piece::Attribute(std::mem::take(&mut current)));
                in_query = false;
            }
            '{' | '}' => return Err(format!("unmatched brace in {template}")),
            c => current.push(c),
        }
    }
    if in_query {
        return Err(format!("unmatched brace in {template}"));
    }
    if !current.is_empty() {
        pieces.push(Piece::Text(current));
    }
    Ok(pieces)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Piece {
        Piece::Text(text.into())
    }

    fn query(query: &str) -> Piece {
        Piece::Attribute(query.into())
    }

    #[test]
    fn a_template_splits_into_text_and_queries() {
        assert_eq!(
            parse_template("http://ex.com/{ID}/{Name}").unwrap(),
            vec![
                text("http://ex.com/"),
                query("ID"),
                text("/"),
                query("Name")
            ]
        );
    }

    #[test]
    fn escapes_stand_for_the_character() {
        assert_eq!(
            parse_template(r"\{{a\}b}\\").unwrap(),
            vec![text("{"), query("a}b"), text(r"\")]
        );
    }

    #[test]
    fn invalid_templates_are_errors() {
        for template in ["{a", "a}", "{a{b}}", "{}", r"\a", r"a\"] {
            assert!(parse_template(template).is_err(), "{template}");
        }
    }
}
