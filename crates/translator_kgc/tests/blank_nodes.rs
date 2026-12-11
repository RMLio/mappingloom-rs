//! The keys of fresh blank nodes and unnamed gather heads, which the
//! kg-construct cases, each with one triples map per term map, don't tell
//! apart: each triples map has its own, and the copies of one share them.

use std::collections::BTreeSet;

use serde_json::Value;
use translator_kgc::translate;

/// The distinct keys in the plan of `triples_maps`, over two JSON sources.
fn keys(triples_maps: &str) -> BTreeSet<String> {
    let mapping = format!(
        "@prefix rml: <http://w3id.org/rml/> .
        @prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
        @prefix : <http://example.com/> .
        :a rml:source [ a rml:RelativePathSource ; rml:path \"a.json\" ] ;
          rml:referenceFormulation rml:JSONPath ; rml:iterator \"$.*\" .
        :b rml:source [ a rml:RelativePathSource ; rml:path \"b.json\" ] ;
          rml:referenceFormulation rml:JSONPath ; rml:iterator \"$.*\" .
        {triples_maps}"
    );
    let plan = translate(&mapping, Some("http://example.com/"), None)
        .expect("a plan")
        .document();
    let mut keys = BTreeSet::new();
    collect(&serde_json::to_value(plan).unwrap(), &mut keys);
    keys
}

fn collect(value: &Value, keys: &mut BTreeSet<String>) {
    match value {
        Value::Object(object) => {
            for (name, value) in object {
                match (name.as_str(), value) {
                    ("key", Value::String(key)) => {
                        keys.insert(key.clone());
                    }
                    _ => collect(value, keys),
                }
            }
        }
        Value::Array(values) => values.iter().for_each(|v| collect(v, keys)),
        _ => {}
    }
}

/// A blank node subject map without expression, shared by `:tm1`, whose two
/// predicate-object maps split it into two copies, and `:tm2`.
#[test]
fn a_shared_fresh_blank_node_is_fresh_per_triples_map() {
    let keys = keys(
        ":sm rml:termType rml:BlankNode .
        :tm1 rml:logicalSource :a ; rml:subjectMap :sm ;
          rml:predicateObjectMap [ rml:predicate :p ; rml:object 1 ],
            [ rml:predicate :q ; rml:object 2 ] .
        :tm2 rml:logicalSource :b ; rml:subjectMap :sm ;
          rml:predicateObjectMap [ rml:predicate :p ; rml:object 3 ] .",
    );
    assert_eq!(
        keys,
        BTreeSet::from([
            "http://example.com/tm1 http://example.com/sm".into(),
            "http://example.com/tm2 http://example.com/sm".into(),
        ])
    );
}

/// An unnamed gather map shared by the object maps of two triples maps.
#[test]
fn a_shared_unnamed_head_is_fresh_per_triples_map() {
    let keys = keys(
        ":gather rml:gather ( [ rml:reference \"v\" ] ) ;
          rml:gatherAs rdf:List .
        :tm1 rml:logicalSource :a ;
          rml:subjectMap [ rml:template \"http://example.com/a/{id}\" ] ;
          rml:predicateObjectMap [ rml:predicate :p ; rml:objectMap :gather ] .
        :tm2 rml:logicalSource :b ;
          rml:subjectMap [ rml:template \"http://example.com/b/{id}\" ] ;
          rml:predicateObjectMap [ rml:predicate :p ; rml:objectMap :gather ] .",
    );
    assert_eq!(
        keys,
        BTreeSet::from([
            "http://example.com/tm1 http://example.com/gather".into(),
            "http://example.com/tm2 http://example.com/gather".into(),
        ])
    );
}
