//! The IRIs of the RML-KGC vocabulary that the translator reads.

use oxigraph::model::NamedNodeRef;

/// The namespace of RML-KGC.
pub const RML: &str = "http://w3id.org/rml/";

macro_rules! iris {
    ($namespace:literal: $($name:ident = $local:literal),* $(,)?) => {
        $(pub const $name: NamedNodeRef<'static> =
            NamedNodeRef::new_unchecked(concat!($namespace, $local));)*
    };
}

iris! { "http://w3id.org/rml/":
    ALLOW_EMPTY_LIST_AND_CONTAINER = "allowEmptyListAndContainer",
    APPEND = "append",
    BASE_IRI = "baseIRI",
    BLANK_NODE = "BlankNode",
    CHILD_MAP = "childMap",
    CLASS = "class",
    COMPRESSION = "compression",
    CONDITION = "condition",
    CARTESIAN_PRODUCT = "cartesianProduct",
    CONSTANT = "constant",
    CSV = "CSV",
    CURRENT_WORKING_DIRECTORY = "CurrentWorkingDirectory",
    DATATYPE_MAP = "datatypeMap",
    DEFAULT_GRAPH = "defaultGraph",
    ENCODING = "encoding",
    FIELD = "field",
    FIELD_NAME = "fieldName",
    FILE_PATH = "FilePath",
    FUNCTION_EXECUTION = "functionExecution",
    FUNCTION_MAP = "functionMap",
    GATHER = "gather",
    GATHER_AS = "gatherAs",
    GRAPH_MAP = "graphMap",
    INPUT = "input",
    INPUT_VALUE_MAP = "inputValueMap",
    IRI = "IRI",
    INNER_JOIN = "innerJoin",
    ITERATOR = "iterator",
    JOIN_CONDITION = "joinCondition",
    JSON_PATH = "JSONPath",
    LANGUAGE_MAP = "languageMap",
    LEFT_JOIN = "leftJoin",
    LITERAL = "Literal",
    LOGICAL_SOURCE = "logicalSource",
    LOGICAL_TARGET = "logicalTarget",
    MAPPING_DIRECTORY = "MappingDirectory",
    NAMESPACE = "namespace",
    NAMESPACE_PREFIX = "namespacePrefix",
    NAMESPACE_URL = "namespaceURL",
    NULL = "null",
    OBJECT_MAP = "objectMap",
    PARAMETER_MAP = "parameterMap",
    PARENT_LOGICAL_VIEW = "parentLogicalView",
    PARENT_MAP = "parentMap",
    PARENT_TRIPLES_MAP = "parentTriplesMap",
    PATH = "path",
    PREDICATE_MAP = "predicateMap",
    PREDICATE_OBJECT_MAP = "predicateObjectMap",
    REFERENCE = "reference",
    REFERENCE_FORMULATION = "referenceFormulation",
    RELATIVE_PATH_SOURCE = "RelativePathSource",
    RETURN_MAP = "returnMap",
    ROOT = "root",
    SERIALIZATION = "serialization",
    SOURCE = "source",
    SQL2008_QUERY = "SQL2008Query",
    SQL2008_TABLE = "SQL2008Table",
    STRATEGY = "strategy",
    STRUCTURAL_ANNOTATION = "structuralAnnotation",
    SUBJECT_MAP = "subjectMap",
    TARGET = "target",
    TEMPLATE = "template",
    TERM_TYPE = "termType",
    UNSAFE_IRI = "UnsafeIRI",
    UNSAFE_URI = "UnsafeURI",
    URI = "URI",
    VIEW_ON = "viewOn",
    XPATH = "XPath",
    XPATH_REFERENCE_FORMULATION = "XPathReferenceFormulation",
}

// The collection and container classes of RDF, the kinds of a gather map.
iris! { "http://www.w3.org/1999/02/22-rdf-syntax-ns#":
    RDF_ALT = "Alt",
    RDF_BAG = "Bag",
    RDF_LIST = "List",
    RDF_SEQ = "Seq",
}

/// The namespace of CSVW, which describes CSV tables and their dialects.
pub const CSVW: &str = "http://www.w3.org/ns/csvw#";

iris! { "http://www.w3.org/ns/csvw#":
    CSVW_COMMENT_PREFIX = "commentPrefix",
    CSVW_DELIMITER = "delimiter",
    CSVW_DIALECT = "dialect",
    CSVW_ENCODING = "encoding",
    CSVW_HEADER = "header",
    CSVW_NULL = "null",
    CSVW_QUOTE_CHAR = "quoteChar",
    CSVW_TABLE = "Table",
    CSVW_TRIM = "trim",
    CSVW_URL = "url",
}

/// The namespace of D2RQ, which describes database connections.
pub const D2RQ: &str = "http://www.wiwiss.fu-berlin.de/suhl/bizer/D2RQ/0.1#";

iris! { "http://www.wiwiss.fu-berlin.de/suhl/bizer/D2RQ/0.1#":
    D2RQ_DATABASE = "Database",
    D2RQ_JDBC_DRIVER = "jdbcDriver",
    D2RQ_JDBC_DSN = "jdbcDSN",
    D2RQ_PASSWORD = "password",
    D2RQ_USERNAME = "username",
}

/// The namespace of SPARQL 1.1 Service Description.
pub const SD: &str = "http://www.w3.org/ns/sparql-service-description#";

iris! { "http://www.w3.org/ns/sparql-service-description#":
    SD_ENDPOINT = "endpoint",
    SD_SERVICE = "Service",
    SD_SUPPORTED_LANGUAGE = "supportedLanguage",
}

/// The namespace of DCAT.
pub const DCAT: &str = "http://www.w3.org/ns/dcat#";

iris! { "http://www.w3.org/ns/dcat#":
    DCAT_DISTRIBUTION = "Distribution",
    DCAT_DOWNLOAD_URL = "downloadURL",
}

/// The namespace of the W3C Web of Things Thing Description.
pub const TD: &str = "https://www.w3.org/2019/wot/td#";

iris! { "https://www.w3.org/2019/wot/td#":
    TD_HAS_FORM = "hasForm",
    TD_HAS_PROPERTY_AFFORDANCE = "hasPropertyAffordance",
    TD_THING = "Thing",
}

iris! { "https://www.w3.org/2019/wot/hypermedia#":
    HCTL_FOR_CONTENT_TYPE = "forContentType",
    HCTL_HAS_TARGET = "hasTarget",
}

/// The Kafka consumer group of a WoT form, as rml-io-registry's Kafka case
/// (RMLIOREGTC0009a) names it; WoT has no Kafka binding yet.
pub const KAFKA_GROUP_ID: NamedNodeRef<'static> =
    NamedNodeRef::new_unchecked("http://example.org/kafka/groupId");

iris! { "http://www.w3.org/ns/formats/":
    JSON_LD = "JSON-LD",
    N3 = "N3",
    N_QUADS = "N-Quads",
    N_TRIPLES = "N-Triples",
    RDF_JSON = "RDF_JSON",
    RDF_XML = "RDF_XML",
    TRIG = "TriG",
    TURTLE = "Turtle",
    SPARQL_RESULTS_CSV = "SPARQL_Results_CSV",
    SPARQL_RESULTS_JSON = "SPARQL_Results_JSON",
    SPARQL_RESULTS_TSV = "SPARQL_Results_TSV",
    SPARQL_RESULTS_XML = "SPARQL_Results_XML",
}

/// The W3C format IRIs of the SPARQL result formats,
/// the reference formulations of a SPARQL query.
pub const SPARQL_RESULTS: [NamedNodeRef<'static>; 4] = [
    SPARQL_RESULTS_CSV,
    SPARQL_RESULTS_JSON,
    SPARQL_RESULTS_TSV,
    SPARQL_RESULTS_XML,
];

/// The W3C format IRIs of the RDF serializations a logical target may name.
pub const RDF_SERIALIZATIONS: [NamedNodeRef<'static>; 8] = [
    JSON_LD, N3, N_QUADS, N_TRIPLES, RDF_JSON, RDF_XML, TRIG, TURTLE,
];

pub use normalizer::{
    ORIGIN as NF_ORIGIN, PARENT_TRIPLES_MAP as NF_PARENT_TRIPLES_MAP,
};
