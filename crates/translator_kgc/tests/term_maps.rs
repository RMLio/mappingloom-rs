//! Object maps whose expression the kg-construct cases of this crate's
//! snapshots don't cover: a constant literal with a language map
//! (rml-core RMLTC0032a), several conditions (rml-fnml#98) and a function of
//! constants without logical source.

use serde_json::{json, Value};
use translator_kgc::translate;

/// The first expression of type `kind` in the plan of a triples map without
/// logical source whose object map is `object_map`.
fn expression(object_map: &str, kind: &str) -> Value {
    let mapping = format!(
        "@prefix rml: <http://w3id.org/rml/> .
        <http://example.com/tm> rml:subjectMap [ rml:constant <http://example.com/s> ] ;
          rml:predicateObjectMap [ rml:predicate <http://example.com/p> ;
            rml:objectMap {object_map} ] ."
    );
    let plan = translate(&mapping, Some("http://example.com/"), None)
        .expect("a plan")
        .document();
    find(&serde_json::to_value(plan).unwrap(), kind).expect("the expression")
}

fn find(value: &Value, kind: &str) -> Option<Value> {
    match value {
        Value::Object(object) if object.get("type") == Some(&json!(kind)) => {
            Some(value.clone())
        }
        Value::Object(object) => object.values().find_map(|v| find(v, kind)),
        Value::Array(values) => values.iter().find_map(|v| find(v, kind)),
        _ => None,
    }
}

#[test]
fn a_constant_literal_takes_its_language_map() {
    assert_eq!(
        expression(
            "[ rml:constant \"Gaston\" ; rml:languageMap [ rml:constant \"fr-BE\" ] ]",
            "Literal"
        ),
        json!({
            "type": "Literal",
            "inner": {"type": "Constant", "term": {"literal": "Gaston"}},
            "language": {"type": "Constant", "term": {"literal": "fr-BE"}},
        })
    );
}

#[test]
fn a_value_needs_every_condition() {
    let object = expression(
        "[ rml:constant 1 ;
           rml:condition [ rml:constant true ], [ rml:constant false ] ]",
        "If",
    );
    assert_eq!(object["type"], "If");
    assert_eq!(object["value"]["type"], "If");
    assert_eq!(object["value"]["value"]["type"], "Constant");
}

/// A function of constants reads no logical iteration, so its triples map
/// needs no logical source.
#[test]
fn a_function_of_constants_needs_no_logical_source() {
    let function = expression(
        "[ rml:functionExecution [ rml:function <http://example.com/f> ;
             rml:input [ rml:parameter <http://example.com/x> ;
               rml:inputValueMap [ rml:constant \"a\" ] ] ] ]",
        "Function",
    );
    assert_eq!(function["type"], "Function");
}
