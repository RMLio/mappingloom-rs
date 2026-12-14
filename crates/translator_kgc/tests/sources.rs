//! The access of each kind of source description that the kg-construct
//! cases of `translator_new_rml`'s `resources/test/rml-io-tests` lack,
//! on the descriptions of rml-io-registry's cases.

use algemaploom_plan::{Access, Operator};
use translator_kgc::{translate, ErrorKind};

const PREFIXES: &str = "
    @prefix rml: <http://w3id.org/rml/> .
    @prefix d2rq: <http://www.wiwiss.fu-berlin.de/suhl/bizer/D2RQ/0.1#> .
    @prefix sd: <http://www.w3.org/ns/sparql-service-description#> .
    @prefix dcat: <http://www.w3.org/ns/dcat#> .
    @prefix td: <https://www.w3.org/2019/wot/td#> .
    @prefix hctl: <https://www.w3.org/2019/wot/hypermedia#> .
    @prefix formats: <http://www.w3.org/ns/formats/> .
    @prefix kafka: <http://example.org/kafka/> .
    @prefix htv: <http://www.w3.org/2011/http#> .
";

/// A mapping whose one triples map reads `source` with `formulation` and
/// `iterator`, and references `name`.
fn mapping(source: &str, formulation: &str, iterator: &str) -> String {
    format!(
        "{PREFIXES}
        <http://example.com/tm> rml:logicalSource [
            rml:source {source} ;
            rml:referenceFormulation {formulation} ;
            rml:iterator \"\"\"{iterator}\"\"\" ] ;
          rml:subjectMap [ rml:template \"http://example.com/{{name}}\" ] ;
          rml:predicateObjectMap [
            rml:predicate <http://example.com/p> ; rml:object 1 ] ."
    )
}

/// The access of the plan's one Source.
fn access(mapping: &str) -> Access {
    let plan = translate(mapping, Some("http://example.com/"), None)
        .expect("a plan")
        .document();
    let accesses: Vec<Access> = plan
        .nodes
        .into_iter()
        .filter_map(|node| match node.operator {
            Operator::Read(read) => Some(read.access),
            _ => None,
        })
        .collect();
    match accesses.as_slice() {
        [access] => access.clone(),
        _ => panic!("one Read, not {accesses:?}"),
    }
}

fn error_codes(mapping: &str) -> Vec<(ErrorKind, &'static str)> {
    translate(mapping, Some("http://example.com/"), None)
        .expect_err("an error")
        .iter()
        .map(|error| (error.kind, error.code))
        .collect()
}

fn thing(target: &str) -> String {
    format!(
        "[ a rml:Source, td:Thing ; td:hasPropertyAffordance [ td:hasForm [
            hctl:hasTarget \"{target}\" ;
            hctl:forContentType \"application/json\" ;
            kafka:groupId \"group\" ] ] ]"
    )
}

#[test]
fn a_database_with_a_table_or_a_query() {
    let database = "[ a d2rq:Database ;
        d2rq:jdbcDSN \"CONNECTIONDSN\" ;
        d2rq:jdbcDriver \"com.mysql.cj.jdbc.Driver\" ;
        d2rq:username \"root\" ; d2rq:password \"\" ]";
    let expected = Access::Database {
        dsn: "CONNECTIONDSN".into(),
        driver: Some("com.mysql.cj.jdbc.Driver".into()),
        username: Some("root".into()),
        password: Some("".into()),
    };
    assert_eq!(
        access(&mapping(database, "rml:SQL2008Table", "Person")),
        expected
    );
    assert_eq!(
        access(&mapping(
            database,
            "rml:SQL2008Query",
            "SELECT * FROM Person"
        )),
        expected
    );
    assert_eq!(
        error_codes(&mapping(database, "rml:JSONPath", "$")),
        [(ErrorKind::Mapping, "source")]
    );
}

#[test]
fn a_sparql_endpoint_answers_a_query_in_a_result_format() {
    let service = "[ a rml:Source, sd:Service ;
        sd:endpoint <http://dbpedia.org/sparql/> ;
        sd:supportedLanguage sd:SPARQL11Query ]";
    assert_eq!(
        access(&mapping(
            service,
            "formats:SPARQL_Results_CSV",
            "SELECT ?name WHERE { ?s ?p ?name }"
        )),
        Access::SparqlEndpoint {
            endpoint: "http://dbpedia.org/sparql/".into()
        }
    );
    assert_eq!(
        error_codes(&mapping(service, "rml:CSV", "")),
        [(ErrorKind::Mapping, "source")]
    );
}

#[test]
fn a_dcat_distribution_is_read_from_its_download_url() {
    assert_eq!(
        access(&mapping(
            "[ a rml:Source, dcat:Distribution ;
               dcat:downloadURL <http://example.com/Friends.json> ]",
            "rml:JSONPath",
            "$[*]"
        )),
        Access::Url {
            url: "http://example.com/Friends.json".into(),
            content_type: None
        }
    );
}

#[test]
fn a_thing_is_read_by_the_scheme_of_its_form() {
    let read = |target| access(&mapping(&thing(target), "rml:JSONPath", "$"));
    assert_eq!(
        read("http://example.com/Friends.json"),
        Access::Url {
            url: "http://example.com/Friends.json".into(),
            content_type: Some("application/json".into())
        }
    );
    assert_eq!(
        read("kafka://localhost/topic"),
        Access::Kafka {
            brokers: "localhost:9092".into(),
            topic: "topic".into(),
            group_id: Some("group".into())
        }
    );
    assert_eq!(
        read("ws://localhost:8080/students"),
        Access::WebSocket {
            url: "ws://localhost:8080/students".into()
        }
    );
    assert_eq!(
        error_codes(&mapping(
            &thing("mqtt://localhost/topic"),
            "rml:JSONPath",
            "$"
        )),
        [(ErrorKind::Unsupported, "source")]
    );
    assert_eq!(
        error_codes(&mapping(&thing("kafka://localhost"), "rml:JSONPath", "$")),
        [(ErrorKind::Mapping, "source")]
    );
    assert_eq!(
        read("kafka://a,b:9093,[::1],[::1]:9094/t"),
        Access::Kafka {
            brokers: "a:9092,b:9093,[::1]:9092,[::1]:9094".into(),
            topic: "t".into(),
            group_id: Some("group".into())
        }
    );
    assert_eq!(
        error_codes(&mapping(&thing("kafka:///t"), "rml:JSONPath", "$")),
        [(ErrorKind::Mapping, "source")]
    );
    assert_eq!(
        error_codes(&mapping(
            &thing("kafka://localhost/t?group=x"),
            "rml:JSONPath",
            "$"
        )),
        [(ErrorKind::Unsupported, "source")]
    );
}

/// An HTTP method or header changes what is read, so it is not dropped.
#[test]
fn every_property_of_a_form_is_read() {
    let thing = "[ a td:Thing ; td:hasPropertyAffordance [ td:hasForm [
        hctl:hasTarget \"http://example.com/Friends.json\" ;
        htv:methodName \"POST\" ] ] ]";
    assert_eq!(
        error_codes(&mapping(thing, "rml:JSONPath", "$")),
        [(ErrorKind::Unsupported, "source")]
    );
}

#[test]
fn a_file_url_is_a_file() {
    assert_eq!(
        access(&mapping(
            "[ a dcat:Distribution ; dcat:downloadURL <file:///data/x.json> ]",
            "rml:JSONPath",
            "$"
        )),
        Access::File {
            path: "/data/x.json".into(),
            root: algemaploom_plan::Root::CurrentWorkingDirectory
        }
    );
}

#[test]
fn a_query_needs_an_iterator_and_a_result_format() {
    let service = "[ a sd:Service ; sd:endpoint <http://example.com/sparql> ]";
    let without_iterator = format!(
        "{PREFIXES}
        <http://example.com/tm> rml:logicalSource [
            rml:source {service} ;
            rml:referenceFormulation formats:SPARQL_Results_CSV ] ;
          rml:subjectMap [ rml:template \"http://example.com/{{name}}\" ] ;
          rml:predicateObjectMap [
            rml:predicate <http://example.com/p> ; rml:object 1 ] ."
    );
    assert_eq!(
        error_codes(&without_iterator),
        [(ErrorKind::Mapping, "source")]
    );
    assert_eq!(
        error_codes(&mapping(service, "formats:Turtle", "SELECT * {}")),
        [(ErrorKind::Unsupported, "source")]
    );
}

/// Joins of streams are deferred.
#[test]
fn a_join_of_a_stream_is_unsupported() {
    let mapping = format!(
        "{PREFIXES}
        <http://example.com/child> rml:logicalSource [
            rml:source {} ; rml:referenceFormulation rml:JSONPath ;
            rml:iterator \"$\" ] ;
          rml:subjectMap [ rml:template \"http://example.com/{{id}}\" ] ;
          rml:predicateObjectMap [ rml:predicate <http://example.com/p> ;
            rml:objectMap [ rml:parentTriplesMap <http://example.com/parent> ;
              rml:joinCondition [ rml:child \"id\" ; rml:parent \"id\" ] ] ] .
        <http://example.com/parent> rml:logicalSource [
            rml:source [ a rml:FilePath ; rml:path \"p.json\" ] ;
            rml:referenceFormulation rml:JSONPath ; rml:iterator \"$\" ] ;
          rml:subjectMap [ rml:template \"http://example.com/p/{{id}}\" ] .",
        thing("kafka://localhost/t")
    );
    assert_eq!(
        error_codes(&mapping),
        [(ErrorKind::Unsupported, "unbounded-join")]
    );
}

#[test]
fn an_unknown_property_of_a_description_is_unsupported() {
    assert_eq!(
        error_codes(&mapping(
            "[ a dcat:Distribution ;
               dcat:accessURL <http://example.com/> ;
               dcat:downloadURL <http://example.com/Friends.json> ]",
            "rml:JSONPath",
            "$"
        )),
        [(ErrorKind::Unsupported, "source")]
    );
}

/// RML-IO allows each property of a logical source once, besides a
/// description's null values.
#[test]
fn a_property_of_a_logical_source_is_given_once() {
    let file = |path: &str, more: &str| {
        format!("[ a rml:RelativePathSource ; rml:path \"{path}\" {more} ]")
    };
    for mapping in [
        mapping(
            &format!("{}, {}", file("a.json", ""), file("b.json", "")),
            "rml:JSONPath",
            "$",
        ),
        mapping(
            &file("a.json", "; rml:compression rml:gzip, rml:zip"),
            "rml:JSONPath",
            "$",
        ),
        mapping(
            &file("a.json", ""),
            "rml:JSONPath ; rml:iterator \"$.a\"",
            "$",
        ),
    ] {
        assert_eq!(
            error_codes(&mapping),
            [(ErrorKind::Mapping, "repeated-property")],
            "{mapping}"
        );
    }
}

/// A CSV source iterates per row (RML-IO).
#[test]
fn a_csv_source_has_no_iterator() {
    assert_eq!(
        error_codes(&mapping(
            "[ a rml:RelativePathSource ; rml:path \"a.csv\" ]",
            "rml:CSV",
            "$"
        )),
        [(ErrorKind::Mapping, "source")]
    );
}
