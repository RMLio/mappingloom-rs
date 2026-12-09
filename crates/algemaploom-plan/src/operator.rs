use schemars::JsonSchema;
use serde::Serialize;

use crate::expression::{Expression, Term};

/// An operator of the plan graph.
/// A Read has no input and a Target no output;
/// a Join takes a Left and a Right input,
/// a Union and a Target any number of inputs,
/// and every other operator exactly one.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "type", content = "config")]
pub enum Operator {
    // boxed, since a Read and an Iterate are much larger than the other operators
    Read(Box<ReadOp>),
    Iterate(Box<IterateOp>),
    Extend(ExtendOp),
    Project(ProjectOp),
    Rename(RenameOp),
    Number(NumberOp),
    Join(JoinOp),
    /// The bag union of inputs with equal schemas.
    Union,
    Serializer(SerializerOp),
    Target(TargetOp),
}

/// The attribute of a Read's documents.
pub const DOCUMENT: &str = "document";

/// Gives the documents of a data source, one tuple each, bound to [`DOCUMENT`]:
/// one for a file, a URL, a database or an endpoint,
/// one per message for Kafka and WebSocket.
/// The documents carry the source's dialect and null values,
/// which the Iterates on them apply.
#[derive(Debug, Clone, PartialEq, Default, Serialize, JsonSchema)]
pub struct ReadOp {
    pub access: Access,
    /// The name of the character encoding of the data, such as `UTF-16`;
    /// absent for the format's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compression: Option<Compression>,
    /// The CSV dialect of a CSVW table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dialect: Option<Dialect>,
    /// The values that stand for no value, besides the format's own null.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub null_values: Vec<String>,
}

/// Evaluates a query on each value of its input attribute
/// (a document, or a value with or without its node),
/// and gives one tuple per result, in order:
/// the input tuple with `ordinal` bound to the result's position,
/// `bound` to the result if given,
/// and each field to the list of its query's values on the result.
/// The ordinal and the bound attribute replace an input attribute of the same name.
/// The ordinal of an Iterate on a Read counts its results across documents.
/// An outer Iterate keeps a tuple without results once, with these attributes absent.
/// Without query language and iterator, each value is its own one result.
/// An Iterate that reads a node does so along a path from the Iterate that bound it,
/// through operators with one consumer each, none a Join, Union or Number.
#[derive(Debug, Clone, PartialEq, Default, Serialize, JsonSchema)]
pub struct IterateOp {
    /// The attribute whose values are iterated.
    pub input: String,
    /// The IRI of the query language of the iterator and the field references:
    /// a reference formulation such as JSONPath, CSV or SQL2008Query,
    /// or a SPARQL result format, whose iterator is a SPARQL query;
    /// absent for a `OneRecord` document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query_language: Option<String>,
    /// The query; absent for the query language's default iterator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iterator: Option<String>,
    /// The prefixes that XPath queries use.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub namespaces: Vec<Namespace>,
    /// Whether each value's lexical form is parsed as a document of the query language,
    /// with its default dialect and the null values of the document the value came from.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub parse: bool,
    /// The attribute of each result's position, `#` for an Iterate on a Read.
    pub ordinal: String,
    /// Whether a tuple without results stays.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outer: bool,
    /// The attribute of the result itself, with its node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound: Option<String>,
    pub fields: Vec<Field>,
}

/// Where a Read reads its documents.
/// A Read with `Kafka` or `WebSocket` access is unbounded:
/// each message is a document of its own.
#[derive(Debug, Clone, PartialEq, Default, Serialize, JsonSchema)]
#[serde(tag = "type")]
pub enum Access {
    /// A file, at `path` relative to `root`.
    File { path: String, root: Root },
    /// A document on the web, read with an HTTP GET.
    Url {
        url: String,
        /// The media type to request.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content_type: Option<String>,
    },
    /// A relational database; the iterator is a table name or an SQL query.
    Database {
        /// The JDBC connection URL.
        dsn: String,
        /// The class name of the JDBC driver.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        driver: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        username: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<String>,
    },
    /// A SPARQL endpoint; the iterator is the query.
    SparqlEndpoint { endpoint: String },
    /// The messages of a Kafka topic.
    Kafka {
        /// The bootstrap servers, as `host:port` pairs separated by commas.
        brokers: String,
        topic: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        group_id: Option<String>,
    },
    /// The messages of a WebSocket.
    WebSocket { url: String },
    /// One record without values.
    #[default]
    OneRecord,
}

impl Access {
    /// Whether the access ends: every access but one of messages.
    pub fn bounded(&self) -> bool {
        !matches!(self, Access::Kafka { .. } | Access::WebSocket { .. })
    }
}

/// The directory a relative file path starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub enum Root {
    MappingDirectory,
    CurrentWorkingDirectory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub enum Compression {
    Gzip,
    Zip,
    TarGzip,
    TarXz,
}

/// A prefix of XPath queries and the namespace IRI it stands for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Namespace {
    pub prefix: String,
    pub iri: String,
}

/// The CSV dialect of a CSVW table (CSVW `csvw:Dialect`);
/// an absent property takes the CSVW default.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, JsonSchema)]
pub struct Dialect {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delimiter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote_char: Option<String>,
    /// Whether the first row names the columns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<bool>,
    /// `true`, `false`, `start` or `end`: which whitespace around a cell is removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trim: Option<String>,
    /// A row that starts with it is a comment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment_prefix: Option<String>,
}

/// A list field: the attribute bound to the values of a query per record.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Field {
    pub attribute: String,
    pub reference: String,
    /// Whether the query gives at most one value per record.
    pub single_valued: bool,
}

/// Binds new attributes, each to the list its expression gives on the input tuple.
/// An expression reads input attributes only, never a sibling's.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct ExtendOp {
    pub pairs: Vec<ExtendPair>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct ExtendPair {
    pub attribute: String,
    pub expression: Expression,
    /// The mapping nodes the expression comes from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub origin: Vec<String>,
}

/// Keeps the listed attributes.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct ProjectOp {
    pub attributes: Vec<String>,
}

/// Renames attributes; the others keep their names.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct RenameOp {
    pub pairs: Vec<RenamePair>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct RenamePair {
    pub from: String,
    pub to: String,
}

/// Binds `attribute` to the zero-based position of each tuple,
/// with the tuples ordered by the attributes `order`, ordinals compared in turn;
/// an absent value sorts first.
/// It replaces an input attribute of the same name,
/// and gives nothing until its input ends, so it reads a bounded input only.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct NumberOp {
    pub attribute: String,
    pub order: Vec<String>,
}

/// Joins the tuples of its Left and Right inputs, whose schemas are disjoint.
/// A pair holds for a Left tuple t and a Right tuple t′
/// if some value of t's attribute equals some value of t′'s
/// as SPARQL's `=` finds them, on their natural datatypes
/// (numbers by value across their datatypes, never a string and a number),
/// so an absent attribute never matches;
/// a tuple pair matches if every pair holds,
/// so a Join without pairs gives the cartesian product.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct JoinOp {
    pub kind: JoinKind,
    pub pairs: Vec<JoinPair>,
    /// The attribute of the zero-based rank of t′ among t's matches,
    /// which are ordered by the Right attributes `order` as a Number orders them;
    /// absent for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ordinal: Option<String>,
    /// The Right attributes that order a Left tuple's matches,
    /// for `ordinal` and for a Nest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// What a Nest binds; absent for the other kinds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nest: Option<Nest>,
}

/// The attribute `into` that a Nest binds, for each Left tuple, to the
/// concatenation of the Right attribute `from` over its matches.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Nest {
    pub into: String,
    pub from: String,
}

/// What a Join gives for its matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub enum JoinKind {
    /// The union t ∪ t′ of every matching tuple pair.
    Inner,
    /// The inner result, and each Left tuple without match, with the Right attributes absent.
    LeftOuter,
    /// One tuple per Left tuple t: t with `nest.into` bound to the values of
    /// `nest.from` of its matches, ordered by `order`, the empty list for none.
    Nest,
}

/// A Left and a Right attribute whose values a Join compares.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct JoinPair {
    pub left: String,
    pub right: String,
}

/// Per tuple and pattern, one quad per combination of the four positions' lists;
/// an absent position gives none.
/// Per tuple and collection pattern, the gather values of its subject, in each
/// of its graphs, reach the Target without a quad, which writes their auxiliary
/// triples only.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct SerializerOp {
    pub patterns: Vec<QuadPattern>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<CollectionPattern>,
}

/// The collections of a gather subject map whose triples map has no
/// predicate-object maps: a subject and an optional graph, and no quad.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct CollectionPattern {
    pub subject: Position,
    /// Absent for the default graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph: Option<Position>,
    /// The mapping nodes the pattern comes from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub origin: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct QuadPattern {
    pub subject: Position,
    pub predicate: Position,
    pub object: Position,
    /// Absent for the default graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph: Option<Position>,
    /// The mapping nodes the pattern comes from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub origin: Vec<String>,
}

/// A position of a quad pattern:
/// an attribute, `{"attribute": …}`,
/// or a constant term, `{"term": …}`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Position {
    Attribute {
        attribute: String,
    },
    Constant {
        term: Term,
        /// The mapping nodes the constant comes from.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        origin: Vec<String>,
    },
}

/// Writes the set of the quads of its inputs.
/// The default Target has no description:
/// it takes its destination and serialization from the engine.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct TargetOp {
    pub default: bool,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub description: Option<TargetDescription>,
}

/// Where and how a Target that is not the default writes.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct TargetDescription {
    pub access: TargetAccess,
    /// The IRI of the serialization, a W3C format such as
    /// `http://www.w3.org/ns/formats/N-Quads`.
    pub serialization: String,
    /// The name of the character encoding, such as `UTF-16`;
    /// absent for UTF-8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compression: Option<Compression>,
}

/// Where a Target writes.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "type")]
pub enum TargetAccess {
    /// A file, at `path` relative to `root`.
    File { path: String, root: Root },
}
