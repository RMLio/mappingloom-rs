//! The logical views that the kg-construct cases of `translator_new_rml`'s
//! `resources/test/rml-lv-tests` lack: the `#` of views on views, and fields
//! that query values without node.

use algemaploom_plan::{Expression, NumberOp, Operator};
use translator_kgc::{translate, ErrorKind};

const PREFIXES: &str = "
    @prefix rml: <http://w3id.org/rml/> .
    @prefix : <http://example.com/> .
    @prefix td: <https://www.w3.org/2019/wot/td#> .
    @prefix hctl: <https://www.w3.org/2019/wot/hypermedia#> .
";

/// A JSON source of people with items, `views` on it, and a triples map on
/// `:view` whose subject is `template`.
fn mapping(views: &str, template: &str) -> String {
    format!(
        "{PREFIXES}
        :source a rml:LogicalSource ;
          rml:source [ a rml:RelativePathSource ; rml:path \"people.json\" ] ;
          rml:referenceFormulation rml:JSONPath ;
          rml:iterator \"$.people[*]\" .
        {views}
        :tm rml:logicalSource :view ;
          rml:subjectMap [ rml:template \"http://example.com/{template}\" ] ;
          rml:predicateObjectMap [
            rml:predicate :p ; rml:object 1 ] ."
    )
}

/// A view on `on` with one expression field `name` of reference `reference`.
fn view(view: &str, on: &str, reference: &str) -> String {
    format!(
        ":{view} rml:viewOn :{on} ;
          rml:field [ rml:fieldName \"name\" ; rml:reference \"{reference}\" ] ."
    )
}

fn numbers(mapping: &str) -> Vec<NumberOp> {
    translate(mapping, Some("http://example.com/"), None)
        .expect("a plan")
        .document()
        .nodes
        .into_iter()
        .filter_map(|node| match node.operator {
            Operator::Number(number) => Some(number),
            _ => None,
        })
        .collect()
}

fn error_codes(mapping: &str) -> Vec<(ErrorKind, &'static str)> {
    translate(mapping, Some("http://example.com/"), None)
        .expect_err("an error")
        .iter()
        .map(|error| (error.kind, error.code))
        .collect()
}

/// RMLLVTC0000d: an inner view with several rows per record numbers them.
#[test]
fn the_index_of_a_view_on_a_view_numbers_the_inner_rows() {
    let views = format!(
        "{}\n{}",
        view("items", "source", "$.items[*]"),
        view("view", "items", "name")
    );
    let expected = NumberOp {
        attribute: "v1:#".into(),
        order: vec!["#".into(), "v0:name.#".into()],
    };
    assert_eq!(numbers(&mapping(&views, "{#}")), vec![expected]);
    // without a reference to #, the view on a view streams
    assert_eq!(numbers(&mapping(&views, "{name}")), vec![]);
}

/// Each level of views on views that a reference reaches numbers its rows.
#[test]
fn three_levels_of_views_number_in_turn() {
    let views = format!(
        "{}\n{}\n{}",
        view("items", "source", "$.items[*]"),
        view("names", "items", "name"),
        view("view", "names", "#")
    );
    let expected = NumberOp {
        attribute: "v1:#".into(),
        order: vec!["#".into(), "v0:name.#".into()],
    };
    assert_eq!(numbers(&mapping(&views, "{name}")), vec![expected]);
}

/// An inner view with one row per record gives its record's `#`.
#[test]
fn a_view_on_a_view_with_one_row_per_record_keeps_its_index() {
    let views = format!(
        "{}\n{}",
        view("names", "source", "$.name"),
        view("view", "names", "name")
    );
    assert_eq!(numbers(&mapping(&views, "{#}")), vec![]);
}

/// A function-valued expression field (RML-LV fields are expression maps,
/// RML-FNML makes any expression map function-valued): an Extend calls the
/// function on each record, with the input's query read from the record.
#[test]
fn a_field_takes_the_value_of_a_function_execution() {
    let views = ":view rml:viewOn :source ;
          rml:field [ rml:fieldName \"name\" ;
            rml:functionExecution [
              rml:function :upper ;
              rml:input [ rml:parameter :str ;
                rml:inputValueMap [ rml:reference \"$.name\" ] ] ] ;
            rml:return :out ] .";
    let document =
        translate(&mapping(views, "{name}"), Some("http://example.com/"), None)
            .expect("a plan")
            .document();
    let mut queried = Vec::new();
    let mut calls = Vec::new();
    for node in document.nodes {
        match node.operator {
            Operator::Iterate(iterate) => queried.extend(
                iterate
                    .fields
                    .into_iter()
                    .map(|f| (f.reference, f.attribute)),
            ),
            Operator::Extend(extend) => calls.extend(
                extend.pairs.into_iter().map(|pair| pair.expression).filter(
                    |expression| {
                        matches!(expression, Expression::Function { .. })
                    },
                ),
            ),
            _ => {}
        }
    }
    let [Expression::Function {
        function,
        output,
        parameters,
    }] = calls.as_slice()
    else {
        panic!("one function call: {calls:?}");
    };
    assert_eq!(function, "http://example.com/upper");
    assert_eq!(output.as_deref(), Some("http://example.com/out"));
    let [parameter] = parameters.as_slice() else {
        panic!("one parameter: {parameters:?}");
    };
    let Expression::Reference { attribute } = &parameter.value else {
        panic!("a reference: {parameter:?}");
    };
    assert!(
        queried.contains(&("$.name".to_string(), attribute.clone())),
        "{attribute} reads $.name: {queried:?}"
    );
}

/// A CSV field's value has no node, so a field under it that queries it,
/// with a reference or through a function's input, is a mapping error; it
/// parses the value with a reference formulation of its own instead.
#[test]
fn a_query_on_a_value_without_node_is_a_mapping_error() {
    for inner in [
        "rml:reference \"$.type\"",
        "rml:functionExecution [ rml:function :upper ;
           rml:input [ rml:parameter :str ;
             rml:inputValueMap [ rml:reference \"$.type\" ] ] ]",
    ] {
        let mapping = format!(
            "{PREFIXES}
            :source a rml:LogicalSource ;
              rml:source [ a rml:RelativePathSource ; rml:path \"people.csv\" ] ;
              rml:referenceFormulation rml:CSV .
            :view rml:viewOn :source ;
              rml:field [ rml:fieldName \"items\" ; rml:reference \"items\" ;
                rml:field [ rml:fieldName \"type\" ; {inner} ] ] .
            :tm rml:logicalSource :view ;
              rml:subjectMap [ rml:template \"http://example.com/{{items.type}}\" ] ;
              rml:predicateObjectMap [ rml:predicate :p ; rml:object 1 ] ."
        );
        assert_eq!(
            error_codes(&mapping),
            vec![(ErrorKind::Mapping, "field")],
            "{inner}"
        );
    }
}

/// A field's function input with an IRI term type takes the base IRI of the
/// triples map that reads the view.
#[test]
fn a_field_function_input_with_an_iri_term_type_takes_the_base_iri() {
    let views = ":view rml:viewOn :source ;
          rml:field [ rml:fieldName \"name\" ;
            rml:functionExecution [
              rml:function :upper ;
              rml:input [ rml:parameter :str ;
                rml:inputValueMap [ rml:template \"{$.name}\" ;
                  rml:termType rml:IRI ] ] ] ] .";
    let mapping =
        mapping(views, "{name}") + ":tm rml:baseIRI <http://example.com/tm/> .";
    let document = translate(&mapping, Some("http://example.com/"), None)
        .expect("a plan")
        .document();
    let bases: Vec<_> = document
        .nodes
        .into_iter()
        .filter_map(|node| match node.operator {
            Operator::Extend(extend) => Some(extend.pairs),
            _ => None,
        })
        .flatten()
        .filter_map(|pair| match pair.expression {
            Expression::Function { parameters, .. } => Some(parameters),
            _ => None,
        })
        .flatten()
        .map(|parameter| match parameter.value {
            Expression::Iri { base, .. } => base,
            other => panic!("an IRI: {other:?}"),
        })
        .collect();
    assert_eq!(bases, [Some("http://example.com/tm/".to_string())]);
}

/// A view whose IRIs take the base IRI of the triples map that reads it gives
/// each reader other values, so two readers with different base IRIs are a
/// mapping error; a view that generates no IRI may have both.
#[test]
fn a_view_with_iris_read_with_two_base_iris_is_a_mapping_error() {
    for (term_type, codes) in [
        ("rml:IRI", vec![(ErrorKind::Mapping, "view-base-iri")]),
        ("rml:Literal", vec![]),
    ] {
        let views = format!(
            ":view rml:viewOn :source ;
              rml:field [ rml:fieldName \"name\" ;
                rml:functionExecution [
                  rml:function :upper ;
                  rml:input [ rml:parameter :str ;
                    rml:inputValueMap [ rml:template \"{{$.name}}\" ;
                      rml:termType {term_type} ] ] ] ] ."
        );
        let mapping = mapping(&views, "{name}")
            + ":tm rml:baseIRI <http://example.com/tm/> .
            :other rml:logicalSource :view ;
              rml:baseIRI <http://example.com/other/> ;
              rml:subjectMap [ rml:template \"http://example.com/{name}\" ] ;
              rml:predicateObjectMap [ rml:predicate :p ; rml:object 2 ] .";
        let found = match translate(&mapping, Some("http://example.com/"), None)
        {
            Ok(_) => vec![],
            Err(errors) => errors.iter().map(|e| (e.kind, e.code)).collect(),
        };
        assert_eq!(found, codes, "{term_type}");
    }
}

/// A view `view` that joins `parent` on `name`, with a join field `field`
/// of the parent's `name`.
fn join(view: &str, parent: &str, field: &str) -> String {
    format!(
        ":{view} rml:innerJoin [ rml:parentLogicalView :{parent} ;
          rml:joinCondition [ rml:child \"name\" ; rml:parent \"name\" ] ;
          rml:field [ rml:fieldName \"{field}\" ; rml:reference \"name\" ] ] ."
    )
}

/// A view that joins a view with a join of its own names each join's
/// attributes apart.
#[test]
fn a_join_of_a_view_with_a_join_has_attributes_of_its_own() {
    let views = format!(
        "{}
{}
{}
{}
{}",
        view("view", "source", "$.name"),
        view("parent", "source", "$.name"),
        view("grandparent", "source", "$.name"),
        join("view", "parent", "other"),
        join("parent", "grandparent", "other")
    );
    let plan = translate(
        &mapping(&views, "{other}"),
        Some("http://example.com/"),
        None,
    );
    assert!(plan.is_ok(), "{:?}", plan.err());
}

/// RMLLVTC0009b for an iterable field: a join's field meets any field.
#[test]
fn a_join_field_with_the_name_of_an_iterable_field_is_a_mapping_error() {
    let views = format!(
        ":view rml:viewOn :source ;
          rml:field [ rml:fieldName \"name\" ; rml:reference \"$.name\" ] ;
          rml:field [ rml:fieldName \"item\" ; rml:iterator \"$.items[*]\" ] .
        {}
{}",
        view("parent", "source", "$.name"),
        join("view", "parent", "item")
    );
    assert_eq!(
        error_codes(&mapping(&views, "{item.#}")),
        vec![(ErrorKind::Mapping, "field-name")]
    );
}

/// Joins of streams are deferred.
#[test]
fn a_view_join_of_a_stream_is_unsupported() {
    let views = format!(
        ":stream a rml:LogicalSource ;
          rml:source [ a rml:Source, td:Thing ; td:hasPropertyAffordance [ td:hasForm [
            hctl:hasTarget \"ws://localhost:8080\" ;
            hctl:forContentType \"application/json\" ] ] ] ;
          rml:referenceFormulation rml:JSONPath ;
          rml:iterator \"$\" .
        {}
{}
{}",
        view("view", "source", "$.name"),
        view("parent", "stream", "$.name"),
        join("view", "parent", "other")
    );
    assert_eq!(
        error_codes(&mapping(&views, "{other}")),
        vec![(ErrorKind::Unsupported, "unbounded-join")]
    );
}

/// RMLLVTC0006i: a view join has a join condition, as a referencing object
/// map over another logical source has.
#[test]
fn a_view_join_without_join_condition_is_a_mapping_error() {
    let views = format!(
        "{}
{}
:view rml:innerJoin [ rml:parentLogicalView :parent ;
  rml:field [ rml:fieldName \"other\" ; rml:reference \"name\" ] ] .",
        view("view", "source", "$.name"),
        view("parent", "source", "$.name")
    );
    assert_eq!(
        error_codes(&mapping(&views, "{other}")),
        vec![(ErrorKind::Mapping, "view")]
    );
}
