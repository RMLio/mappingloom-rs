//! The logical views that the kg-construct cases of `translator_new_rml`'s
//! `resources/test/rml-lv-tests` lack: the `#` of views on views, and fields
//! that query values without node.

use algemaploom_plan::{NumberOp, Operator};
use translator_kgc::{translate, ErrorKind};

const PREFIXES: &str = "
    @prefix rml: <http://w3id.org/rml/> .
    @prefix : <http://example.com/> .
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
    translate(mapping, Some("http://example.com/"))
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
    translate(mapping, Some("http://example.com/"))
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
