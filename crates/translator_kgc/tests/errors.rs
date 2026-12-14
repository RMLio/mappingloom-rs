//! Mapping errors that no kg-construct case covers, each on a small mapping
//! with one triples map.

use algemaploom_plan::Operator;
use translator_kgc::{translate, ErrorKind};

/// The error codes of a triples map with `subject` as subject map and `pom`
/// as predicate-object map.
fn error_codes(subject: &str, pom: &str) -> Vec<(ErrorKind, &'static str)> {
    let mapping = format!(
        "@prefix rml: <http://w3id.org/rml/> .
        @prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
        @prefix formats: <http://www.w3.org/ns/formats/> .
        <http://example.com/tm> rml:subjectMap {subject} ;
          rml:predicateObjectMap {pom} ."
    );
    translate(&mapping, Some("http://example.com/"), None)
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
fn a_property_that_rml_allows_once_is_given_once() {
    for (subject, object_map) in [
        (
            "[ rml:constant <http://example.com/s> ] ;
             rml:baseIRI <http://example.com/a/>, <http://example.com/b/>",
            "[ rml:constant 1 ]",
        ),
        (SUBJECT, "[ rml:constant \"a\" ; rml:termType rml:Literal, rml:IRI ]"),
        (
            SUBJECT,
            "[ rml:constant \"a\" ; rml:datatype <http://example.com/a>,
                 <http://example.com/b> ]",
        ),
        (
            SUBJECT,
            "[ rml:parentTriplesMap <http://example.com/a>, <http://example.com/b> ]",
        ),
        (
            SUBJECT,
            "[ rml:functionExecution [
                 rml:function <http://example.com/f>, <http://example.com/g> ] ]",
        ),
        (
            SUBJECT,
            "[ rml:constant 1 ; rml:logicalTarget [
                 rml:target [ a rml:FilePath ; rml:path \"a.nq\" ],
                   [ a rml:FilePath ; rml:path \"b.nq\" ] ] ]",
        ),
        (
            SUBJECT,
            "[ rml:constant 1 ; rml:logicalTarget [
                 rml:target [ a rml:FilePath ; rml:path \"a.nq\" ] ;
                 rml:serialization formats:N-Quads, formats:N-Triples ] ]",
        ),
    ] {
        assert_eq!(
            error_codes(
                subject,
                &format!(
                    "[ rml:predicate <http://example.com/p> ;
                       rml:objectMap {object_map} ]"
                )
            ),
            [(ErrorKind::Mapping, "repeated-property")],
            "{subject} {object_map}"
        );
    }
}

/// RML-Core's shapes give `rml:baseIRI` an IRI; the normalizer gives a
/// triples map with another one no base IRI of the processor.
#[test]
fn a_base_iri_is_an_iri() {
    assert_eq!(
        error_codes(
            "[ rml:constant <http://example.com/s> ] ;
             rml:baseIRI \"http://example.com/\"",
            "[ rml:predicate <http://example.com/p> ; rml:object 1 ]"
        ),
        [(ErrorKind::Mapping, "base-iri")]
    );
}

/// A literal class would give `rdf:type` a literal (BURP: a mapping error).
#[test]
fn a_class_is_an_iri() {
    assert_eq!(
        error_codes(
            "[ rml:constant <http://example.com/s> ; rml:class \"C\" ]",
            "[ rml:predicate <http://example.com/p> ; rml:object 1 ]"
        ),
        [(ErrorKind::Mapping, "class")]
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
            (ErrorKind::Mapping, "expression-without-logical-source"),
            (ErrorKind::Unsupported, "target"),
            (ErrorKind::Mapping, "invalid-template")
        ]
    );
}

/// Each would overwrite the other's output; an absolute path names one file
/// whatever its root.
#[test]
fn two_logical_targets_on_one_file_are_a_mapping_error() {
    for (path, root) in [
        ("./out.nq", ""),
        ("/tmp/out.nq", "rml:root rml:MappingDirectory"),
    ] {
        let target = |serialization, root| {
            format!(
                "[ rml:target [ a rml:FilePath ; rml:path \"{path}\" ; {root} ] ;
                   rml:serialization formats:{serialization} ]"
            )
        };
        assert_eq!(
            error_codes(
                &format!(
                    "[ rml:constant <http://example.com/s> ; rml:logicalTarget {} ]",
                    target("N-Quads", root)
                ),
                &format!(
                    "[ rml:predicate <http://example.com/p> ;
                       rml:objectMap [ rml:constant 1 ; rml:logicalTarget {} ] ]",
                    target("Turtle", "")
                )
            ),
            [(ErrorKind::Mapping, "target")],
            "{path} {root}"
        );
    }
}

/// A root means nothing for an absolute path, so two logical targets that
/// differ only in it are one Target.
#[test]
fn two_logical_targets_on_one_absolute_path_share_a_target() {
    let target = |root| {
        format!(
            "[ rml:target [ a rml:FilePath ; rml:path \"/tmp/out.nq\" ; {root} ] ;
               rml:serialization formats:N-Quads ]"
        )
    };
    let mapping = format!(
        "@prefix rml: <http://w3id.org/rml/> .
        @prefix formats: <http://www.w3.org/ns/formats/> .
        <http://example.com/tm> rml:subjectMap [ rml:constant <http://example.com/s> ;
            rml:logicalTarget {} ] ;
          rml:predicateObjectMap [ rml:predicate <http://example.com/p> ;
            rml:objectMap [ rml:constant 1 ; rml:logicalTarget {} ] ] .",
        target("rml:root rml:MappingDirectory"),
        target("")
    );
    let document = translate(&mapping, Some("http://example.com/"), None)
        .expect("a plan")
        .document();
    let files = document
        .nodes
        .iter()
        .filter(|node| {
            matches!(&node.operator, Operator::Target(target) if !target.default)
        })
        .count();
    assert_eq!(files, 1);
}

/// A graph map of the default graph routes to its logical target as any
/// graph map does, so it meets the subject map's target on the same file.
#[test]
fn the_default_graph_map_keeps_its_logical_target() {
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
                "[ rml:predicate <http://example.com/p> ; rml:object 1 ;
                   rml:graphMap [ rml:constant rml:defaultGraph ;
                                  rml:logicalTarget {} ] ]",
                target("Turtle")
            )
        ),
        [(ErrorKind::Mapping, "target")]
    );
}

/// A function map or return map gives no term of a triple, so it has no
/// logical target.
#[test]
fn a_logical_target_is_a_node_on_a_term_map() {
    let target = "rml:logicalTarget [ rml:target [ a rml:FilePath ;
        rml:path \"out.nq\" ] ]";
    for (subject, object_map) in [
        (
            "[ rml:constant <http://example.com/s> ; rml:logicalTarget \"t\" ]"
                .to_string(),
            "[ rml:constant 1 ]".to_string(),
        ),
        (
            SUBJECT.to_string(),
            format!(
                "[ rml:functionExecution [ rml:functionMap [
                     rml:constant <http://example.com/f> ; {target} ] ] ]"
            ),
        ),
        (
            SUBJECT.to_string(),
            format!(
                "[ rml:functionExecution [ rml:function <http://example.com/f> ] ;
                   rml:returnMap [ rml:constant <http://example.com/o> ;
                     {target} ] ]"
            ),
        ),
    ] {
        assert_eq!(
            error_codes(
                &subject,
                &format!(
                    "[ rml:predicate <http://example.com/p> ;
                       rml:objectMap {object_map} ]"
                )
            ),
            [(ErrorKind::Mapping, "logical-target")],
            "{object_map}"
        );
    }
}

#[test]
fn a_condition_is_a_node() {
    assert_eq!(
        error_codes(
            "[ rml:constant <http://example.com/s> ; rml:condition true ]",
            "[ rml:predicate <http://example.com/p> ; rml:object 1 ]"
        ),
        [(ErrorKind::Mapping, "condition")]
    );
}

/// A template, even without braces, needs a logical source (RMLTC0032b).
#[test]
fn a_template_needs_a_logical_source() {
    assert_eq!(
        error_codes(
            "[ rml:template \"http://example.com/s\" ]",
            "[ rml:predicate <http://example.com/p> ; rml:object 1 ]"
        ),
        [(ErrorKind::Mapping, "expression-without-logical-source")]
    );
}

/// Only a string constant of an object map takes a language map; an IRI or
/// a typed constant doesn't.
#[test]
fn only_a_constant_string_takes_a_language_map() {
    for constant in [
        "<http://example.com/o>",
        "\"1\"^^<http://www.w3.org/2001/XMLSchema#int>",
    ] {
        assert_eq!(
            error_codes(
                SUBJECT,
                &format!(
                    "[ rml:predicate <http://example.com/p> ;
                       rml:objectMap [ rml:constant {constant} ;
                         rml:languageMap [ rml:constant \"en\" ] ] ]"
                )
            ),
            [(ErrorKind::Mapping, "datatype-or-language-without-literal")]
        );
    }
}

/// The error codes of a triples map with `subject` as subject map and no
/// predicate-object map.
fn subject_error_codes(subject: &str) -> Vec<(ErrorKind, &'static str)> {
    let mapping = format!(
        "@prefix rml: <http://w3id.org/rml/> .
        @prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
        <http://example.com/tm> rml:subjectMap {subject} ."
    );
    translate(&mapping, None, None)
        .expect_err("an error")
        .iter()
        .map(|error| (error.kind, error.code))
        .collect()
}

#[test]
fn the_subject_map_of_a_triples_map_without_pom_is_checked() {
    assert_eq!(
        subject_error_codes("[ rml:reference \"a\" ; rml:template \"{a}\" ]"),
        [(ErrorKind::Mapping, "expressions")]
    );
}

/// The graph maps of such a subject map are checked too: they are the graphs
/// of a gather subject map's collections, and give nothing otherwise.
#[test]
fn the_graph_maps_of_a_triples_map_without_pom_are_checked() {
    assert_eq!(
        subject_error_codes(
            "[ rml:template \"{a}\" ;
               rml:graphMap [ rml:reference \"a\" ; rml:template \"{a}\" ] ]"
        ),
        [(ErrorKind::Mapping, "expressions")]
    );
    assert_eq!(
        subject_error_codes(
            "[ rml:gather ( [ rml:constant \"a\" ] ) ; rml:gatherAs rdf:List ;
               rml:graphMap [ rml:reference \"a\" ; rml:template \"{a}\" ] ]"
        ),
        [(ErrorKind::Mapping, "expressions")]
    );
}

#[test]
fn a_gather_map_has_one_kind() {
    assert_eq!(
        error_codes(
            SUBJECT,
            "[ rml:predicate <http://example.com/p> ;
               rml:objectMap [ rml:gather ( [ rml:reference \"a\" ] ) ] ]"
        ),
        [(ErrorKind::Mapping, "gather")]
    );
}

#[test]
fn a_gather_map_has_members() {
    assert_eq!(
        error_codes(
            SUBJECT,
            "[ rml:predicate <http://example.com/p> ;
               rml:objectMap [ rml:gather () ; rml:gatherAs rdf:Bag ] ]"
        ),
        [(ErrorKind::Mapping, "gather")]
    );
    assert_eq!(
        error_codes(
            SUBJECT,
            "[ rml:predicate <http://example.com/p> ;
               rml:objectMap [ rml:gather ( [ rml:reference \"a\" ] ),
                   ( [ rml:reference \"b\" ] ) ;
                 rml:gatherAs rdf:Bag ] ]"
        ),
        [(ErrorKind::Mapping, "gather")]
    );
}

#[test]
fn only_a_gather_map_has_a_strategy() {
    assert_eq!(
        error_codes(
            SUBJECT,
            "[ rml:predicate <http://example.com/p> ;
               rml:objectMap [ rml:reference \"a\" ;
                 rml:strategy rml:cartesianProduct ] ]"
        ),
        [(ErrorKind::Mapping, "gather")]
    );
}

/// A head takes RML-Core's default term type of its position, which is a
/// literal for a reference in an object map.
#[test]
fn a_gather_map_is_no_literal() {
    for term_type in ["rml:termType rml:Literal ;", ""] {
        assert_eq!(
            error_codes(
                SUBJECT,
                &format!(
                    "[ rml:predicate <http://example.com/p> ;
                       rml:objectMap [ rml:reference \"a\" ; {term_type}
                         rml:gather ( [ rml:reference \"a\" ] ) ;
                         rml:gatherAs rdf:List ] ]"
                )
            ),
            [(ErrorKind::Mapping, "invalid-term-type")],
            "{term_type}"
        );
    }
}

#[test]
fn an_unnamed_gather_map_is_no_predicate() {
    assert_eq!(
        error_codes(
            SUBJECT,
            "[ rml:predicateMap [ rml:gather ( [ rml:reference \"a\" ] ) ;
                 rml:gatherAs rdf:List ] ;
               rml:object 1 ]"
        ),
        [(ErrorKind::Mapping, "invalid-term-type")]
    );
}

/// A collection is no graph name (RMLTC-CC-0013-GM).
#[test]
fn a_gather_map_as_graph_map_is_a_mapping_error() {
    assert_eq!(
        error_codes(
            SUBJECT,
            "[ rml:predicate <http://example.com/p> ; rml:object 1 ;
               rml:graphMap [ rml:template \"g/{a}\" ;
                 rml:gather ( [ rml:reference \"a\" ] ) ;
                 rml:gatherAs rdf:List ] ]"
        ),
        [(ErrorKind::Mapping, "invalid-term-type")]
    );
}

#[test]
fn a_join_with_a_gather_subject_map_is_unsupported() {
    let mapping = "@prefix rml: <http://w3id.org/rml/> .
        @prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
        <http://example.com/parent>
          rml:logicalSource [ rml:source [ a rml:FilePath ; rml:path \"p.csv\" ] ;
            rml:referenceFormulation rml:CSV ] ;
          rml:subjectMap [ rml:gather ( [ rml:reference \"a\" ] ) ;
            rml:gatherAs rdf:List ] ;
          rml:predicateObjectMap [ rml:predicate <http://example.com/p> ;
            rml:object 1 ] .
        <http://example.com/child>
          rml:logicalSource [ rml:source [ a rml:FilePath ; rml:path \"c.csv\" ] ;
            rml:referenceFormulation rml:CSV ] ;
          rml:subjectMap [ rml:template \"c/{a}\" ] ;
          rml:predicateObjectMap [ rml:predicate <http://example.com/p> ;
            rml:objectMap [ rml:gather ( [
                rml:parentTriplesMap <http://example.com/parent> ] ) ;
              rml:gatherAs rdf:List ] ] .";
    let errors =
        translate(mapping, None, None).expect_err("an unsupported error");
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

/// RMLTC0008d-JSON: over a logical source that is not effectively equal to
/// its parent's, a referencing object map has a join condition.
#[test]
fn a_join_over_another_source_has_a_join_condition() {
    let mapping = "@prefix rml: <http://w3id.org/rml/> .
        <http://example.com/parent>
          rml:logicalSource [ rml:source [ a rml:FilePath ; rml:path \"p.csv\" ] ;
            rml:referenceFormulation rml:CSV ] ;
          rml:subjectMap [ rml:template \"p/{a}\" ] .
        <http://example.com/child>
          rml:logicalSource [ rml:source [ a rml:FilePath ; rml:path \"c.csv\" ] ;
            rml:referenceFormulation rml:CSV ] ;
          rml:subjectMap [ rml:template \"c/{a}\" ] ;
          rml:predicateObjectMap [ rml:predicate <http://example.com/p> ;
            rml:objectMap [
              rml:parentTriplesMap <http://example.com/parent> ] ] .";
    let errors = translate(mapping, None, None).expect_err("a mapping error");
    assert_eq!(
        errors.iter().map(|e| (e.kind, e.code)).collect::<Vec<_>>(),
        [(ErrorKind::Mapping, "join-condition")]
    );
}

/// A gather map's referencing member joins as a referencing object map does.
#[test]
fn a_gather_member_over_another_source_has_a_join_condition() {
    let mapping = "@prefix rml: <http://w3id.org/rml/> .
        @prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
        <http://example.com/parent>
          rml:logicalSource [ rml:source [ a rml:FilePath ; rml:path \"p.csv\" ] ;
            rml:referenceFormulation rml:CSV ] ;
          rml:subjectMap [ rml:template \"p/{a}\" ] .
        <http://example.com/child>
          rml:logicalSource [ rml:source [ a rml:FilePath ; rml:path \"c.csv\" ] ;
            rml:referenceFormulation rml:CSV ] ;
          rml:subjectMap [ rml:template \"c/{a}\" ] ;
          rml:predicateObjectMap [ rml:predicate <http://example.com/p> ;
            rml:objectMap [ rml:gather ( [
                rml:parentTriplesMap <http://example.com/parent> ] ) ;
              rml:gatherAs rdf:List ] ] .";
    let errors = translate(mapping, None, None).expect_err("a mapping error");
    assert_eq!(
        errors.iter().map(|e| (e.kind, e.code)).collect::<Vec<_>>(),
        [(ErrorKind::Mapping, "join-condition")]
    );
}

/// Two parents are a mapping error also when both read the child's source,
/// so that `same-source-joins` would inline them.
#[test]
fn two_parents_on_the_same_source_are_a_mapping_error() {
    let mapping = "@prefix rml: <http://w3id.org/rml/> .
        <http://example.com/tm> rml:subjectMap [ rml:constant <http://example.com/s> ] ;
          rml:predicateObjectMap [ rml:predicate <http://example.com/p> ;
            rml:objectMap [ rml:parentTriplesMap <http://example.com/a>,
              <http://example.com/b> ] ] .
        <http://example.com/a> rml:subjectMap [ rml:constant <http://example.com/x> ] .
        <http://example.com/b> rml:subjectMap [ rml:constant <http://example.com/y> ] .";
    let codes: Vec<_> = translate(mapping, Some("http://example.com/"), None)
        .expect_err("a mapping error")
        .iter()
        .map(|error| (error.kind, error.code))
        .collect();
    assert_eq!(codes, [(ErrorKind::Mapping, "repeated-property")]);
}
