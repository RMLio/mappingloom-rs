//! Term maps whose expression the kg-construct cases of this crate's
//! snapshots don't cover: a constant literal with a language map
//! (rml-core RMLTC0032a), several conditions (rml-fnml#98), a function of
//! constants without logical source, and the base IRI of a function input in
//! an inlined parent subject map.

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

/// A parent subject map that `same-source-joins` inlines takes its parent's
/// base IRI, also in the IRI inputs of its function (BURP: the parent's).
#[test]
fn an_inlined_parent_function_input_takes_the_parents_base_iri() {
    let mapping = "@prefix rml: <http://w3id.org/rml/> .
        @prefix ex: <http://example.com/> .
        ex:source rml:source [ a rml:RelativePathSource ; rml:path \"a.json\" ] ;
          rml:referenceFormulation rml:JSONPath ; rml:iterator \"$[*]\" .
        ex:child rml:logicalSource ex:source ; rml:baseIRI <http://child.org/> ;
          rml:subjectMap [ rml:template \"c/{id}\" ] ;
          rml:predicateObjectMap [ rml:predicate ex:p ;
            rml:objectMap [ rml:parentTriplesMap ex:parent ;
              rml:joinCondition [ rml:child \"id\" ; rml:parent \"id\" ] ] ] .
        ex:parent rml:logicalSource ex:source ; rml:baseIRI <http://parent.org/> ;
          rml:subjectMap [ rml:functionExecution [ rml:function ex:f ;
            rml:input [ rml:parameter ex:x ;
              rml:inputValueMap [ rml:template \"p/{id}\" ;
                rml:termType rml:IRI ] ] ] ] .";
    let plan = translate(mapping, Some("http://example.com/"), None)
        .expect("a plan")
        .document();
    let plan = serde_json::to_value(plan).unwrap();
    let mut functions = Vec::new();
    all(&plan, "Function", &mut functions);
    assert!(!functions.is_empty(), "{plan}");
    for function in functions {
        let iri = find(&function, "Iri").expect("an IRI input");
        assert_eq!(iri["base"], "http://parent.org/", "{function}");
    }
}

/// Every expression of type `kind` in `value`.
fn all(value: &Value, kind: &str, found: &mut Vec<Value>) {
    match value {
        Value::Object(object) => {
            if object.get("type") == Some(&json!(kind)) {
                found.push(value.clone());
            }
            object.values().for_each(|v| all(v, kind, found));
        }
        Value::Array(values) => values.iter().for_each(|v| all(v, kind, found)),
        _ => {}
    }
}
