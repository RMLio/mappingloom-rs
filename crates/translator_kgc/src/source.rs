//! The Read and the Iterate of a triples map: its logical source and the
//! fields of its queries (Algorithm 2), or a logical view.

use algemaploom_plan::{
    Access, Compression, Dialect, Field, IterateOp, JoinOp, Namespace,
    Operator, ReadOp, Root, DOCUMENT,
};
use oxigraph::model::vocab::rdf;
use oxigraph::model::{NamedNodeRef, NamedOrBlankNodeRef, TermRef};

use crate::mapping::{as_node, string, text, Mapping};
use crate::term_map::{base_iri, Context};
use crate::view::View;
use crate::{vocab, Error, ErrorKind};

/// The tuples a triples map reads: the Read of its data source, the Iterate
/// of its records, with `#` and one field per query, and for a logical view
/// the operators of its fields.
#[derive(Debug)]
pub struct Source {
    pub read: ReadOp,
    pub iterate: IterateOp,
    /// The operators after the Iterate.
    pub then: Vec<Then>,
    /// The attributes that a join's parent side renames, so that its schema
    /// and the child's are disjoint; the other attributes are the queries'.
    pub renamed: Vec<String>,
}

impl Source {
    fn new(read: ReadOp, iterate: IterateOp) -> Self {
        Self {
            read,
            iterate: IterateOp {
                input: DOCUMENT.into(),
                ordinal: "#".into(),
                ..iterate
            },
            then: Vec::new(),
            renamed: vec!["#".into(), DOCUMENT.into()],
        }
    }
}

/// An operator after the Iterate of a source.
#[derive(Debug)]
pub enum Then {
    /// An operator with one input, and its origin.
    Operator(Operator, Vec<String>),
    /// A Join, whose Left input is the operators before it, and whose Right
    /// input is a source of its own, with the origin of its logical source.
    Join {
        join: JoinOp,
        right: Box<Source>,
        right_origin: Vec<String>,
        origin: Vec<String>,
    },
}

/// What a triples map reads: a logical source, which it reads with the fields
/// of its queries, or a logical view, translated up to its rows.
pub enum Logical<'a> {
    Source(NamedOrBlankNodeRef<'a>),
    View(Box<View>),
}

impl<'a> Logical<'a> {
    pub fn new(
        mapping: &Mapping,
        triples_map: NamedOrBlankNodeRef<'a>,
    ) -> Result<Self, Error> {
        match mapping.node(triples_map, vocab::LOGICAL_SOURCE) {
            Some(view) if mapping.object(view, vocab::VIEW_ON).is_some() => {
                let base_iri = base_iri(mapping, triples_map)?;
                Ok(Logical::View(Box::new(View::new(mapping, view, base_iri)?)))
            }
            _ => Ok(Logical::Source(triples_map)),
        }
    }

    /// The tuples, with each query bound to its attribute, and the origins
    /// of their sources.
    pub fn source(
        self,
        mapping: &Mapping,
        context: &Context,
    ) -> Result<(Source, Vec<String>), Error> {
        match self {
            Logical::Source(triples_map) => {
                source(mapping, triples_map, context)
            }
            Logical::View(view) => view.source(&context.queries),
        }
    }
}

/// The Read and Iterate of the logical source of `triples_map`, with one
/// field per query of `context`. A triples map without logical source, whose
/// term maps are constants, blank nodes without expression and function
/// executions of those, reads one record (K7).
fn source(
    mapping: &Mapping,
    triples_map: NamedOrBlankNodeRef<'_>,
    context: &Context,
) -> Result<(Source, Vec<String>), Error> {
    let queries = &context.queries;
    let Some(node) = mapping.node(triples_map, vocab::LOGICAL_SOURCE) else {
        if context.reads_iteration || !queries.is_empty() {
            return Err(Error::new(
                ErrorKind::Mapping,
                "expression-without-logical-source",
                "a reference or a template needs a logical source".into(),
            )
            .at(mapping.origin(triples_map)));
        }
        return Ok((
            Source::new(ReadOp::default(), IterateOp::default()),
            vec![],
        ));
    };
    let (mut source, query_language) = logical_source(mapping, node)?;
    source.iterate.fields = queries
        .iter()
        .map(|(query, attribute)| Field {
            attribute: attribute.clone(),
            reference: query.clone(),
            single_valued: single_valued(query_language, query),
        })
        .collect();
    Ok((source, vec![mapping.origin(node)]))
}

/// The Read and Iterate of a logical source, without fields, and its query
/// language.
pub(crate) fn logical_source<'a>(
    mapping: &'a Mapping,
    logical_source: NamedOrBlankNodeRef<'a>,
) -> Result<(Source, NamedNodeRef<'a>), Error> {
    let origin = mapping.origin(logical_source);
    let unsupported = |message: String| {
        Error::new(ErrorKind::Unsupported, "source", message).at(origin.clone())
    };
    let invalid = |message: String| {
        Error::new(ErrorKind::Mapping, "source", message).at(origin.clone())
    };
    mapping
        .only_known_properties(
            logical_source,
            &[vocab::SOURCE, vocab::REFERENCE_FORMULATION, vocab::ITERATOR],
        )
        .map_err(unsupported)?;
    let description = mapping
        .only_one(logical_source, vocab::SOURCE)?
        .and_then(as_node)
        .ok_or_else(|| invalid("a logical source has a source".into()))?;
    let (query_language, namespaces) =
        reference_formulation(mapping, logical_source)
            .map_err(|failure| failure.into_error(&unsupported, &invalid))?;
    let mut source = Source::new(
        ReadOp::default(),
        IterateOp {
            query_language: Some(query_language.as_str().into()),
            iterator: string(
                mapping.only_one(logical_source, vocab::ITERATOR)?,
            ),
            namespaces,
            ..IterateOp::default()
        },
    );
    describe(mapping, description, &mut source.read)
        .map_err(|failure| failure.into_error(&unsupported, &invalid))?;
    check_query_language(&source.read.access, query_language)
        .map_err(|failure| failure.into_error(&unsupported, &invalid))?;
    let queries_by_iterator = [vocab::SQL2008_TABLE, vocab::SQL2008_QUERY]
        .contains(&query_language)
        || vocab::SPARQL_RESULTS.contains(&query_language);
    if queries_by_iterator && source.iterate.iterator.is_none() {
        return Err(invalid(format!(
            "a logical source with reference formulation {query_language} \
             has an iterator: its table or query"
        )));
    }
    // CSV iterates per row (RML-IO)
    if query_language == vocab::CSV && source.iterate.iterator.is_some() {
        return Err(invalid("a CSV logical source has no iterator".into()));
    }
    Ok((source, query_language))
}

/// Why a source can't be translated: a feature the translator doesn't
/// handle yet, or a description that RML-IO doesn't allow.
pub(crate) enum Failure {
    Unsupported(String),
    Invalid(String),
    /// An error that has its own code and origin.
    Error(Error),
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Failure::Error(error)
    }
}

impl Failure {
    pub(crate) fn into_error(
        self,
        unsupported: &impl Fn(String) -> Error,
        invalid: &impl Fn(String) -> Error,
    ) -> Error {
        match self {
            Failure::Unsupported(message) => unsupported(message),
            Failure::Invalid(message) => invalid(message),
            Failure::Error(error) => error,
        }
    }
}

/// The query language of a logical source, and the namespaces of an XPath
/// reference formulation.
fn reference_formulation<'a>(
    mapping: &'a Mapping,
    logical_source: NamedOrBlankNodeRef<'a>,
) -> Result<(NamedNodeRef<'a>, Vec<Namespace>), Failure> {
    let Some(formulation) =
        mapping.only_one(logical_source, vocab::REFERENCE_FORMULATION)?
    else {
        return Err(Failure::Invalid(
            "a logical source has a reference formulation".into(),
        ));
    };
    if let TermRef::NamedNode(language) = formulation {
        if [
            vocab::CSV,
            vocab::JSON_PATH,
            vocab::XPATH,
            vocab::SQL2008_TABLE,
            vocab::SQL2008_QUERY,
        ]
        .contains(&language)
            || vocab::SPARQL_RESULTS.contains(&language)
        {
            return Ok((language, vec![]));
        }
    }
    match as_node(formulation) {
        Some(node)
            if has_type(mapping, node, vocab::XPATH_REFERENCE_FORMULATION) =>
        {
            Ok((vocab::XPATH, namespaces(mapping, node)?))
        }
        _ => Err(Failure::Unsupported(format!(
            "the reference formulation {formulation}"
        ))),
    }
}

/// The namespaces of an XPath reference formulation, sorted by prefix.
fn namespaces(
    mapping: &Mapping,
    formulation: NamedOrBlankNodeRef<'_>,
) -> Result<Vec<Namespace>, Failure> {
    mapping
        .only_known_properties(formulation, &[vocab::NAMESPACE])
        .map_err(Failure::Unsupported)?;
    let mut namespaces = mapping
        .objects(formulation, vocab::NAMESPACE)
        .into_iter()
        .map(|namespace| {
            let namespace = as_node(namespace).ok_or_else(|| {
                Failure::Invalid("a namespace is a node".into())
            })?;
            mapping
                .only_known_properties(
                    namespace,
                    &[vocab::NAMESPACE_PREFIX, vocab::NAMESPACE_URL],
                )
                .map_err(Failure::Unsupported)?;
            match (
                string(mapping.object(namespace, vocab::NAMESPACE_PREFIX)),
                text(mapping.object(namespace, vocab::NAMESPACE_URL)),
            ) {
                (Some(prefix), Some(iri)) => Ok(Namespace { prefix, iri }),
                _ => Err(Failure::Invalid(
                    "a namespace has a prefix and a URL".into(),
                )),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    namespaces.sort_by(|a, b| a.prefix.cmp(&b.prefix));
    Ok(namespaces)
}

/// Fills in the Read of a source description by its type: its access,
/// encoding, compression, dialect and null values.
fn describe(
    mapping: &Mapping,
    description: NamedOrBlankNodeRef<'_>,
    source: &mut ReadOp,
) -> Result<(), Failure> {
    // RML-IO's properties of every source description
    let common = [vocab::NULL, vocab::ENCODING, vocab::COMPRESSION];
    let rml = |known: &[NamedNodeRef<'_>]| {
        let known: Vec<_> = common.iter().chain(known).copied().collect();
        mapping
            .only_known_properties(description, &known)
            .map_err(Failure::Unsupported)
    };
    let only = |node, namespace, known: &[NamedNodeRef<'_>]| {
        mapping
            .only_known_properties_in(node, namespace, known)
            .map_err(Failure::Unsupported)
    };
    let types = mapping.objects(description, rdf::TYPE);
    let is = |class: NamedNodeRef<'_>| types.contains(&class.into());
    source.access = if is(vocab::FILE_PATH) || is(vocab::RELATIVE_PATH_SOURCE) {
        rml(&[vocab::PATH, vocab::ROOT])?;
        let path = string(mapping.object(description, vocab::PATH))
            .ok_or_else(|| {
                Failure::Invalid("a file path source has a path".into())
            })?;
        Access::File {
            path,
            root: root(mapping, description)?,
        }
    } else if is(vocab::CSVW_TABLE) {
        rml(&[])?;
        only(
            description,
            vocab::CSVW,
            &[vocab::CSVW_URL, vocab::CSVW_DIALECT, vocab::CSVW_NULL],
        )?;
        // rml-io-registry keeps an empty cell as a value (RMLIOREGTC0012h),
        // so only the table's own csvw:null values are nulls
        source.null_values.extend(
            mapping
                .objects(description, vocab::CSVW_NULL)
                .into_iter()
                .filter_map(|null| string(Some(null))),
        );
        if let Some(dialect) = mapping.node(description, vocab::CSVW_DIALECT) {
            source.dialect = Some(csvw_dialect(mapping, dialect, source)?);
        }
        let url = text(mapping.object(description, vocab::CSVW_URL))
            .ok_or_else(|| {
                Failure::Invalid("a CSVW table has a csvw:url".into())
            })?;
        // CSVW resolves a relative URL against the description's document.
        if has_scheme(&url) {
            url_access(url, None)
        } else {
            Access::File {
                path: url,
                root: Root::MappingDirectory,
            }
        }
    } else if is(vocab::D2RQ_DATABASE) {
        rml(&[])?;
        only(
            description,
            vocab::D2RQ,
            &[
                vocab::D2RQ_JDBC_DSN,
                vocab::D2RQ_JDBC_DRIVER,
                vocab::D2RQ_USERNAME,
                vocab::D2RQ_PASSWORD,
            ],
        )?;
        Access::Database {
            dsn: text(mapping.object(description, vocab::D2RQ_JDBC_DSN))
                .ok_or_else(|| {
                    Failure::Invalid("a database has a d2rq:jdbcDSN".into())
                })?,
            driver: string(
                mapping.object(description, vocab::D2RQ_JDBC_DRIVER),
            ),
            username: string(mapping.object(description, vocab::D2RQ_USERNAME)),
            password: string(mapping.object(description, vocab::D2RQ_PASSWORD)),
        }
    } else if is(vocab::SD_SERVICE) {
        rml(&[])?;
        only(
            description,
            vocab::SD,
            &[vocab::SD_ENDPOINT, vocab::SD_SUPPORTED_LANGUAGE],
        )?;
        Access::SparqlEndpoint {
            endpoint: text(mapping.object(description, vocab::SD_ENDPOINT))
                .ok_or_else(|| {
                    Failure::Invalid("a SPARQL service has an endpoint".into())
                })?,
        }
    } else if is(vocab::DCAT_DISTRIBUTION) {
        rml(&[])?;
        only(description, vocab::DCAT, &[vocab::DCAT_DOWNLOAD_URL])?;
        let url = text(mapping.object(description, vocab::DCAT_DOWNLOAD_URL))
            .ok_or_else(|| {
            Failure::Unsupported(
                "a DCAT distribution without dcat:downloadURL".into(),
            )
        })?;
        url_access(url, None)
    } else if is(vocab::TD_THING) {
        rml(&[])?;
        thing(mapping, description)?
    } else {
        let mut types: Vec<String> =
            types.iter().map(ToString::to_string).collect();
        types.sort();
        return Err(Failure::Unsupported(format!(
            "a source description of type {}",
            if types.is_empty() {
                "none".into()
            } else {
                types.join(", ")
            }
        )));
    };
    source.null_values.extend(
        mapping
            .objects(description, vocab::NULL)
            .into_iter()
            .filter_map(|null| string(Some(null))),
    );
    source.null_values.sort();
    source.null_values.dedup();
    if let Some(encoding) = mapping.only_one(description, vocab::ENCODING)? {
        source.encoding = Some(rml_encoding(encoding)?);
    }
    source.compression = compression(mapping, description)?;
    Ok(())
}

/// The root of a file path description;
/// RML-IO's default is the current working directory.
pub(crate) fn root(
    mapping: &Mapping,
    description: NamedOrBlankNodeRef<'_>,
) -> Result<Root, Failure> {
    match mapping.object(description, vocab::ROOT) {
        None => Ok(Root::CurrentWorkingDirectory),
        Some(root) if root == vocab::MAPPING_DIRECTORY.into() => {
            Ok(Root::MappingDirectory)
        }
        Some(root) if root == vocab::CURRENT_WORKING_DIRECTORY.into() => {
            Ok(Root::CurrentWorkingDirectory)
        }
        Some(root) => Err(Failure::Invalid(format!("unknown root {root}"))),
    }
}

/// The compression of a source or target description; absent for none.
pub(crate) fn compression(
    mapping: &Mapping,
    description: NamedOrBlankNodeRef<'_>,
) -> Result<Option<Compression>, Failure> {
    match mapping.only_one(description, vocab::COMPRESSION)? {
        None => Ok(None),
        Some(TermRef::NamedNode(compression)) => {
            match compression.as_str().strip_prefix(vocab::RML) {
                Some("none") => Ok(None),
                Some("gzip") => Ok(Some(Compression::Gzip)),
                Some("zip") => Ok(Some(Compression::Zip)),
                Some("targz") => Ok(Some(Compression::TarGzip)),
                Some("tarxz") => Ok(Some(Compression::TarXz)),
                _ => Err(Failure::Unsupported(format!(
                    "the compression {compression}"
                ))),
            }
        }
        Some(other) => Err(Failure::Invalid(format!(
            "the compression {other} is not an IRI"
        ))),
    }
}

/// The CSV dialect of a CSVW table; its `csvw:encoding` is the source's
/// encoding.
fn csvw_dialect(
    mapping: &Mapping,
    dialect: NamedOrBlankNodeRef<'_>,
    source: &mut ReadOp,
) -> Result<Dialect, Failure> {
    mapping
        .only_known_properties_in(
            dialect,
            vocab::CSVW,
            &[
                vocab::CSVW_DELIMITER,
                vocab::CSVW_QUOTE_CHAR,
                vocab::CSVW_HEADER,
                vocab::CSVW_TRIM,
                vocab::CSVW_COMMENT_PREFIX,
                vocab::CSVW_ENCODING,
            ],
        )
        .map_err(Failure::Unsupported)?;
    let value = |property| string(mapping.object(dialect, property));
    if let Some(encoding) = value(vocab::CSVW_ENCODING) {
        source.encoding = Some(encoding);
    }
    let header = match value(vocab::CSVW_HEADER).as_deref() {
        None => None,
        Some("true" | "1") => Some(true),
        Some("false" | "0") => Some(false),
        Some(other) => {
            return Err(Failure::Invalid(format!(
                "csvw:header {other} is not a boolean"
            )))
        }
    };
    Ok(Dialect {
        delimiter: value(vocab::CSVW_DELIMITER),
        quote_char: value(vocab::CSVW_QUOTE_CHAR),
        header,
        trim: value(vocab::CSVW_TRIM),
        comment_prefix: value(vocab::CSVW_COMMENT_PREFIX),
    })
}

/// The access of a WoT Thing Description with one property affordance and
/// one form, by the scheme of the form's target. MQTT is deferred.
fn thing(
    mapping: &Mapping,
    thing: NamedOrBlankNodeRef<'_>,
) -> Result<Access, Failure> {
    mapping
        .only_known_properties_in(
            thing,
            vocab::TD,
            &[vocab::TD_HAS_PROPERTY_AFFORDANCE],
        )
        .map_err(Failure::Unsupported)?;
    let only_one = |node, property, what: &str| match mapping
        .objects(node, property)
        .as_slice()
    {
        [one] => as_node(*one)
            .ok_or_else(|| Failure::Invalid(format!("{what} is a node"))),
        [] => Err(Failure::Invalid(format!("a Thing has {what}"))),
        _ => Err(Failure::Unsupported(format!(
            "a Thing with more than {what}"
        ))),
    };
    let affordance =
        only_one(thing, vocab::TD_HAS_PROPERTY_AFFORDANCE, "one affordance")?;
    mapping
        .only_known_properties_in(affordance, vocab::TD, &[vocab::TD_HAS_FORM])
        .map_err(Failure::Unsupported)?;
    let form = only_one(affordance, vocab::TD_HAS_FORM, "one form")?;
    // every property of a form changes how the source is read,
    // such as an HTTP method or header
    let mut unread: Vec<String> = mapping
        .predicates(form)
        .into_iter()
        .filter(|property| {
            ![
                rdf::TYPE,
                vocab::HCTL_HAS_TARGET,
                vocab::HCTL_FOR_CONTENT_TYPE,
                vocab::KAFKA_GROUP_ID,
            ]
            .contains(property)
        })
        .map(|property| property.to_string())
        .collect();
    unread.sort();
    unread.dedup();
    if !unread.is_empty() {
        return Err(Failure::Unsupported(format!(
            "the form properties {} are not translated yet",
            unread.join(", ")
        )));
    }
    let target = text(mapping.object(form, vocab::HCTL_HAS_TARGET))
        .ok_or_else(|| Failure::Invalid("a form has a target".into()))?;
    let content_type =
        string(mapping.object(form, vocab::HCTL_FOR_CONTENT_TYPE));
    let group_id = string(mapping.object(form, vocab::KAFKA_GROUP_ID));
    let (scheme, rest) = target.split_once("://").ok_or_else(|| {
        Failure::Invalid(format!("the target {target} has no scheme"))
    })?;
    match scheme {
        "http" | "https" => Ok(url_access(target, content_type)),
        "ws" | "wss" => Ok(Access::WebSocket { url: target }),
        "kafka" => kafka(&target, rest, group_id),
        _ => Err(Failure::Unsupported(format!("the target scheme {scheme}"))),
    }
}

/// The access of `kafka://<brokers>/<topic>`,
/// whose brokers are `host[:port]` separated by commas,
/// each on Kafka's default port 9092 unless it names one.
fn kafka(
    target: &str,
    rest: &str,
    group_id: Option<String>,
) -> Result<Access, Failure> {
    let (hosts, topic) = rest.split_once('/').unwrap_or((rest, ""));
    if topic.contains(['?', '#', '/']) {
        return Err(Failure::Unsupported(format!(
            "the Kafka target {target}: only a topic follows the brokers"
        )));
    }
    if topic.is_empty() || hosts.split(',').any(str::is_empty) {
        return Err(Failure::Invalid(format!(
            "the Kafka target {target} names its brokers and a topic"
        )));
    }
    let brokers: Vec<String> = hosts
        .split(',')
        .map(|host| {
            // an IPv6 address is in brackets, and its port follows them
            let has_port = match host.strip_prefix('[') {
                Some(address) => address.contains("]:"),
                None => host.contains(':'),
            };
            if has_port {
                host.to_string()
            } else {
                format!("{host}:9092")
            }
        })
        .collect();
    Ok(Access::Kafka {
        brokers: brokers.join(","),
        topic: topic.into(),
        group_id,
    })
}

/// The access of an absolute URL: a file for `file:`, else a document on
/// the web.
fn url_access(url: String, content_type: Option<String>) -> Access {
    match url.strip_prefix("file://") {
        Some(path) => Access::File {
            path: path.into(),
            root: Root::CurrentWorkingDirectory,
        },
        None => Access::Url { url, content_type },
    }
}

/// The name of an RML-IO encoding, such as `UTF-8` for `rml:UTF-8`.
pub(crate) fn rml_encoding(encoding: TermRef<'_>) -> Result<String, Failure> {
    match encoding {
        TermRef::NamedNode(iri) => iri
            .as_str()
            .strip_prefix(vocab::RML)
            .map(String::from)
            .ok_or_else(|| Failure::Unsupported(format!("the encoding {iri}"))),
        other => Err(Failure::Invalid(format!(
            "the encoding {other} is not an IRI"
        ))),
    }
}

/// Fails on a query language that the access can't answer: SQL needs a
/// database, a database needs SQL, and a SPARQL endpoint answers a SPARQL
/// query in a result format.
fn check_query_language(
    access: &Access,
    query_language: NamedNodeRef<'_>,
) -> Result<(), Failure> {
    let sql =
        [vocab::SQL2008_TABLE, vocab::SQL2008_QUERY].contains(&query_language);
    let sparql = vocab::SPARQL_RESULTS.contains(&query_language);
    let fits = match access {
        Access::Database { .. } => sql,
        Access::SparqlEndpoint { .. } => sparql,
        // a SPARQL query on an RDF file
        Access::File { .. } | Access::Url { .. } => !sql,
        _ => !sql && !sparql,
    };
    if fits {
        Ok(())
    } else {
        Err(Failure::Invalid(format!(
            "the reference formulation {query_language} doesn't fit the source"
        )))
    }
}

fn has_type(
    mapping: &Mapping,
    node: NamedOrBlankNodeRef<'_>,
    class: NamedNodeRef<'_>,
) -> bool {
    mapping.objects(node, rdf::TYPE).contains(&class.into())
}

/// Whether a URL is absolute: it starts with a scheme.
fn has_scheme(url: &str) -> bool {
    url.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    })
}

/// Whether a query gives at most one value per record: a CSV or SQL column,
/// a SPARQL variable, or a JSONPath without wildcard, recursive descent,
/// filter, union or slice. An XPath may select several nodes.
pub(crate) fn single_valued(
    query_language: NamedNodeRef<'_>,
    query: &str,
) -> bool {
    if [vocab::CSV, vocab::SQL2008_TABLE, vocab::SQL2008_QUERY]
        .contains(&query_language)
        || vocab::SPARQL_RESULTS.contains(&query_language)
    {
        true
    } else if query_language == vocab::JSON_PATH {
        !["*", "..", "?", ",", ":"]
            .iter()
            .any(|part| query.contains(part))
    } else {
        false
    }
}
