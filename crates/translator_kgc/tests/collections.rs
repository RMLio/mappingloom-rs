//! The collection patterns of a gather subject map whose triples map has no
//! predicate-object maps, in the graphs that the rml-cc cases lack.

use algemaploom_plan::{CollectionPattern, Operator};
use translator_kgc::translate;

/// The collection patterns of a triples map whose gather subject map has the
/// graph maps `graph_maps`.
fn collections(graph_maps: &str) -> Vec<CollectionPattern> {
    let mapping = format!(
        "@prefix rml: <http://w3id.org/rml/> .
        @prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
        @prefix : <http://example.com/> .
        :tm rml:logicalSource [
            rml:source [ a rml:RelativePathSource ; rml:path \"data.json\" ] ;
            rml:referenceFormulation rml:JSONPath ;
            rml:iterator \"$.*\" ] ;
          rml:subjectMap [
            rml:gather ( [ rml:reference \"$.values.*\" ] ) ;
            rml:gatherAs rdf:List ;
            {graph_maps} ] ."
    );
    translate(&mapping, Some("http://example.com/"), None)
        .expect("a plan")
        .document()
        .nodes
        .into_iter()
        .flat_map(|node| match node.operator {
            Operator::Serializer(serializer) => serializer.collections,
            _ => vec![],
        })
        .collect()
}

/// Equal graph maps are one graph, and a constant default graph is the
/// absent graph, as no graph map is.
#[test]
fn a_collection_pattern_per_graph() {
    // whether each pattern has a graph, in no particular order
    let graphs = |graph_maps| {
        let mut graphs: Vec<_> = collections(graph_maps)
            .into_iter()
            .map(|pattern| pattern.graph.is_some())
            .collect();
        graphs.sort();
        graphs
    };
    assert_eq!(graphs(""), [false]);
    assert_eq!(
        graphs("rml:graphMap [ rml:constant :g ], [ rml:constant :g ]"),
        [true]
    );
    assert_eq!(
        graphs("rml:graphMap [ rml:constant rml:defaultGraph ], [ rml:constant :g ]"),
        [false, true]
    );
}
