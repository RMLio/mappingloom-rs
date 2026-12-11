//! The logical views that the kg-construct cases of `translator_new_rml`'s
//! `resources/test/rml-lv-tests` lack: the `#` of views on views, and fields
//! that query values without node.

use algemaploom_plan::{NumberOp, Operator};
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

/// A CSV field's value has no node, so a field under it parses it with a
/// reference formulation of its own.
#[test]
fn a_query_on_a_value_without_node_is_a_mapping_error() {
    let mapping = format!(
        "{PREFIXES}
        :source a rml:LogicalSource ;
          rml:source [ a rml:RelativePathSource ; rml:path \"people.csv\" ] ;
          rml:referenceFormulation rml:CSV .
        :view rml:viewOn :source ;
          rml:field [ rml:fieldName \"items\" ; rml:reference \"items\" ;
            rml:field [ rml:fieldName \"type\" ; rml:reference \"$.type\" ] ] .
        :tm rml:logicalSource :view ;
          rml:subjectMap [ rml:template \"http://example.com/{{items.type}}\" ] ;
          rml:predicateObjectMap [ rml:predicate :p ; rml:object 1 ] ."
    );
    assert_eq!(error_codes(&mapping), vec![(ErrorKind::Mapping, "field")]);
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
    let plan =
        translate(&mapping(&views, "{other}"), Some("http://example.com/"), None);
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
