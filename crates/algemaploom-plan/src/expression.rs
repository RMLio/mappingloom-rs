use schemars::JsonSchema;
use serde::Serialize;

/// An expression of an Extend: it maps an input tuple to a list of values or terms.
/// Unless stated otherwise,
/// an expression over several lists yields one result per combination of their elements,
/// and nothing if one of them is absent.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "type")]
pub enum Expression {
    /// The list bound to an attribute of the input tuple.
    Reference { attribute: String },
    /// One `xsd:string` value per combination of the values of its attributes,
    /// one value per attribute piece:
    /// the pieces concatenated, each value's lexical form encoded by `encoding`.
    /// Absent if any attribute is absent.
    Template {
        pieces: Vec<Piece>,
        encoding: Encoding,
    },
    /// The one-element list of a complete term.
    Constant { term: Term },
    /// Per value, its lexical form as an IRI if it is an absolute one,
    /// otherwise `base` followed by it;
    /// a data error if neither is a valid IRI.
    Iri {
        inner: Box<Expression>,
        /// The IRI that a relative value follows;
        /// without it, only an absolute value gives an IRI.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base: Option<String>,
    },
    /// As `Iri`, checked for an absolute URI instead of an absolute IRI.
    Uri {
        inner: Box<Expression>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base: Option<String>,
    },
    /// Per value, the blank node with its lexical form as identifier.
    BlankNode { inner: Box<Expression> },
    /// One fresh blank node per tuple, identified by `key` and the values of the `index` attributes.
    /// Expressions with the same key give the same node for the same index values.
    FreshBlankNode {
        key: String,
        /// The attributes that identify the tuple's record, `#` first.
        index: Vec<String>,
    },
    /// Per value, a literal:
    /// its natural RDF literal,
    /// or one literal per datatype of `datatype`,
    /// or one per language tag of `language`.
    Literal {
        inner: Box<Expression>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        datatype: Option<Box<Expression>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<Box<Expression>>,
    },
    /// One call of `function` per combination of its parameters' values,
    /// one value per parameter;
    /// unlike other expressions, a parameter without value is an absent argument.
    /// A call gives no value, one, or a list,
    /// each with the natural datatype of what the function returns.
    Function {
        /// The IRI of the function.
        function: String,
        /// The IRI of the output it gives; absent for its first one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<String>,
        parameters: Vec<Parameter>,
    },
    /// The values of `value`, once per value of `condition` that is the boolean true.
    If {
        condition: Box<Expression>,
        value: Box<Expression>,
    },
    /// The gather values of a gather map (RML-CC): each a head term, a kind and
    /// an ordered list of member terms, which the Target writes as a collection
    /// or container in the graph of each quad that holds it.
    /// With `append`, one gather value per head whose members are the
    /// concatenation of the members' lists, in declaration order, duplicates
    /// kept; with `cartesianProduct`, one per head and combination, with one
    /// value of each member. Without members, a gather value only if
    /// `allow_empty`: a list's head is then `rdf:nil`, a container's has its
    /// type only. A member may be a Gather, whose values are its heads.
    Gather {
        kind: CollectionKind,
        strategy: Strategy,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        allow_empty: bool,
        /// The head of a named collection: one gather value per term, and
        /// within one Target and graph the gather values with one head form
        /// one collection, their members in the order of `index`, then of
        /// their position in the tuple's gather values.
        /// Absent for unnamed collections, whose head is a fresh blank node
        /// per gather value, identified by `key`, the values of `index` and
        /// the gather value's position in the tuple's gather values.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        head: Option<Box<Expression>>,
        key: String,
        /// The attributes of the tuple's iteration index, `#` first.
        index: Vec<String>,
        members: Vec<Expression>,
    },
}

/// The kind of a gather value: an RDF collection or one of the containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub enum CollectionKind {
    List,
    Bag,
    Seq,
    Alt,
}

/// How a Gather combines the values of its members.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub enum Strategy {
    Append,
    CartesianProduct,
}

/// A parameter of a function, by its IRI, and the expression of its values.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Parameter {
    pub parameter: String,
    pub value: Expression,
}

/// A piece of a template: literal text, or an attribute.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Piece {
    Text(String),
    Attribute(String),
}

/// How a template encodes the values of its attributes:
/// IRI-safe (RFC 3987 `iunreserved` kept),
/// URI-safe (RFC 3986 `unreserved` kept),
/// or not at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub enum Encoding {
    IriSafe,
    UriSafe,
    None,
}

/// A complete RDF term, as a constant gives it: `{"iri": …}` or `{"literal": …}`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Term {
    Iri {
        iri: String,
    },
    /// A literal with its lexical form and a datatype IRI or a language tag;
    /// with neither, an `xsd:string`.
    Literal {
        literal: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        datatype: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
    },
}
