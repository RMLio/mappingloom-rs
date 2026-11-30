//! Mapping errors that no kg-construct case covers, each on a small mapping
//! with one triples map.

use translator_kgc::{translate, ErrorKind};

/// The error codes of a triples map with `subject` as subject map and `pom`
/// as predicate-object map.
fn error_codes(subject: &str, pom: &str) -> Vec<(ErrorKind, &'static str)> {
    let mapping = format!(
        "@prefix rml: <http://w3id.org/rml/> .
        @prefix formats: <http://www.w3.org/ns/formats/> .
        <http://example.com/tm> rml:subjectMap {subject} ;
          rml:predicateObjectMap {pom} ."
    );
    translate(&mapping, Some("http://example.com/"))
        .expect_err("a mapping error")
        .iter()
        .map(|error| (error.kind, error.code))
        .collect()
}

const SUBJECT: &str = "[ rml:constant <http://example.com/s> ]";

#[test]
fn a_predicate_object_map_needs_an_object_map() {
    assert_eq!(
        error_codes(SUBJECT, "[ rml:predicate <http://example.com/p> ]"),
        [(ErrorKind::Mapping, "predicate-object-map")]
    );
}

#[test]
fn a_subject_map_is_a_node() {
    assert_eq!(
        error_codes(
            "\"s\"",
            "[ rml:predicate <http://example.com/p> ; rml:object 1 ]"
        ),
        [(ErrorKind::Mapping, "subject-maps")]
    );
}

#[test]
fn a_fresh_blank_node_is_no_predicate() {
    assert_eq!(
        error_codes(
            SUBJECT,
            "[ rml:predicateMap [ rml:termType rml:BlankNode ] ; rml:object 1 ]"
        ),
        [(ErrorKind::Mapping, "invalid-term-type")]
    );
}

#[test]
fn a_constant_keeps_its_own_term_type() {
    assert_eq!(
        error_codes(
            SUBJECT,
            "[ rml:predicate <http://example.com/p> ;
               rml:objectMap [ rml:constant \"a\" ; rml:termType rml:IRI ] ]"
        ),
        [(ErrorKind::Mapping, "invalid-term-type")]
    );
}

#[test]
fn a_term_map_has_one_expression() {
    assert_eq!(
        error_codes(
            "[ rml:reference \"id\" ; rml:template \"http://example.com/{id}\" ]",
            "[ rml:predicate <http://example.com/p> ; rml:object 1 ]"
        ),
        [(ErrorKind::Mapping, "expressions")]
    );
}

#[test]
fn a_function_execution_has_a_function_map() {
    assert_eq!(
        error_codes(
            SUBJECT,
            "[ rml:predicate <http://example.com/p> ;
               rml:objectMap [ rml:functionExecution [] ] ]"
        ),
        [(ErrorKind::Mapping, "function")]
    );
}

/// Which of two would count is undefined, and the normal form has no order.
#[test]
fn a_function_map_is_given_once() {
    assert_eq!(
        error_codes(
            SUBJECT,
            "[ rml:predicate <http://example.com/p> ;
               rml:objectMap [ rml:functionExecution [
                 rml:function <http://example.com/f>, <http://example.com/g> ] ] ]"
        ),
        [(ErrorKind::Mapping, "function")]
    );
}

#[test]
fn only_a_function_valued_term_map_has_a_return_map() {
    assert_eq!(
        error_codes(
            SUBJECT,
            "[ rml:predicate <http://example.com/p> ;
               rml:objectMap [ rml:constant 1 ; rml:return <http://example.com/out> ] ]"
        ),
        [(ErrorKind::Mapping, "function")]
    );
}

#[test]
fn a_non_constant_function_map_is_unsupported() {
    assert_eq!(
        error_codes(
            SUBJECT,
            "[ rml:predicate <http://example.com/p> ;
               rml:objectMap [ rml:functionExecution [
                 rml:functionMap [ rml:template \"http://example.com/{f}\" ] ] ] ]"
        ),
        [(ErrorKind::Unsupported, "function")]
    );
}

#[test]
fn every_term_map_error_is_reported() {
    assert_eq!(
        error_codes(
            "[ rml:template \"{a\" ]",
            "[ rml:predicate <http://example.com/p> ;
               rml:objectMap [ rml:constant 1 ;
                 rml:logicalTarget [ rml:target [] ] ] ]"
        ),
        [
            (ErrorKind::Unsupported, "target"),
            (ErrorKind::Mapping, "invalid-template")
        ]
    );
}

/// Each would overwrite the other's output.
#[test]
fn two_logical_targets_on_one_file_are_a_mapping_error() {
    let target = |serialization| {
        format!(
            "[ rml:target [ a rml:FilePath ; rml:path \"./out.nq\" ] ;
               rml:serialization formats:{serialization} ]"
        )
    };
    assert_eq!(
        error_codes(
            &format!(
                "[ rml:constant <http://example.com/s> ; rml:logicalTarget {} ]",
                target("N-Quads")
            ),
            &format!(
                "[ rml:predicate <http://example.com/p> ;
                   rml:objectMap [ rml:constant 1 ; rml:logicalTarget {} ] ]",
                target("Turtle")
            )
        ),
        [(ErrorKind::Mapping, "target")]
    );
}

#[test]
fn a_logical_target_is_a_node_on_a_term_map() {
    assert_eq!(
        error_codes(
            "[ rml:constant <http://example.com/s> ; rml:logicalTarget \"t\" ]",
            "[ rml:predicate <http://example.com/p> ; rml:object 1 ]"
        ),
        [(ErrorKind::Mapping, "logical-target")]
    );
}

#[test]
fn a_term_map_has_at_most_one_condition() {
    assert_eq!(
        error_codes(
            "[ rml:constant <http://example.com/s> ;
               rml:condition [ rml:constant true ], [ rml:constant false ] ]",
            "[ rml:predicate <http://example.com/p> ; rml:object 1 ]"
        ),
        [(ErrorKind::Mapping, "condition")]
    );
}

#[test]
fn the_subject_map_of_a_triples_map_without_pom_is_checked() {
    let mapping = "@prefix rml: <http://w3id.org/rml/> .
        <http://example.com/tm> rml:subjectMap [
          rml:gather ( [ rml:constant <http://example.com/a> ] ) ] .";
    let errors = translate(mapping, None).expect_err("an unsupported error");
    assert_eq!(
        errors.iter().map(|e| (e.kind, e.code)).collect::<Vec<_>>(),
        [(ErrorKind::Unsupported, "feature")]
    );
}

#[test]
fn a_join_condition_has_one_child_map() {
    assert_eq!(
        error_codes(
            SUBJECT,
            "[ rml:predicate <http://example.com/p> ;
               rml:objectMap [ rml:parentTriplesMap <http://example.com/tm> ;
                 rml:joinCondition [
                   rml:childMap [ rml:constant 1 ], [ rml:constant 2 ] ;
                   rml:parentMap [ rml:constant 1 ] ] ] ]"
        ),
        [(ErrorKind::Mapping, "join-condition")]
    );
}
