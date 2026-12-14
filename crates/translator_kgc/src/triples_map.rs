//! Algorithm 1: the branch of one normalized triples map.

use algemaploom_plan::{
    CollectionPattern, Expression, ExtendOp, ExtendPair, InputRole, JoinKind,
    JoinOp, JoinPair, Nest, NodeIndex, Operator, Plan, Position, ProjectOp,
    QuadPattern, RenameOp, RenamePair, SerializerOp, TargetOp,
};
use oxigraph::model::NamedOrBlankNodeRef;

use crate::mapping::{as_node, Mapping};
use crate::source::{Logical, Source, Then};
use crate::term_map::{check_parent, expression, Context, Role};
use crate::{vocab, Error, ErrorKind};

/// The prefix of the attributes of a join's parent side.
const PARENT: &str = "parent:";

/// The operators of one normalized triples map, before they join the plan.
#[derive(Debug)]
pub struct Branch {
    source: Source,
    source_origin: Vec<String>,
    /// The child keys of the Nest Joins, which an Extend binds before them.
    nest_keys: ExtendOp,
    /// The Nest Joins of the referencing members of its gather maps.
    nests: Vec<Join>,
    extend: ExtendOp,
    /// The Join of a referencing object map, and the Extend after it of the
    /// object from the parent subject map.
    join: Option<(Join, ExtendOp)>,
    serializer: SerializerOp,
    origin: Vec<String>,
    /// The Targets of its term maps; none for the default Target.
    pub targets: Vec<TargetOp>,
}

/// The parent side of a join: the parent's source, with the attributes
/// other than its queries' renamed so that both sides' schemas are
/// disjoint, an Extend with the parent keys (and for a Nest the parent
/// subject), and the Join.
#[derive(Debug)]
struct Join {
    source: Source,
    source_origin: Vec<String>,
    rename: RenameOp,
    keys: ExtendOp,
    join: JoinOp,
    origin: Vec<String>,
}

impl Branch {
    /// Adds the branch to the plan, and returns its Serializer.
    pub fn add_to(self, plan: &mut Plan) -> NodeIndex {
        let mut last = add_source(plan, self.source, self.source_origin);
        if !self.nest_keys.pairs.is_empty() {
            let keys = plan.add(Operator::Extend(self.nest_keys), vec![]);
            plan.connect(last, keys);
            last = keys;
        }
        for nest in self.nests {
            last = add_join(plan, last, nest);
        }
        let extend = plan.add(Operator::Extend(self.extend), vec![]);
        plan.connect(last, extend);
        let tuples = match self.join {
            None => extend,
            Some((join, object)) => {
                let joined = add_join(plan, extend, join);
                let object = plan.add(Operator::Extend(object), vec![]);
                plan.connect(joined, object);
                object
            }
        };
        // Algorithm 1 projects onto the attributes of the patterns.
        let quads = self.serializer.patterns.iter().flat_map(|pattern| {
            [
                Some(&pattern.subject),
                Some(&pattern.predicate),
                Some(&pattern.object),
                pattern.graph.as_ref(),
            ]
        });
        let collections =
            self.serializer.collections.iter().flat_map(|pattern| {
                [Some(&pattern.subject), pattern.graph.as_ref()]
            });
        let mut attributes: Vec<String> = quads
            .chain(collections)
            .flatten()
            .filter_map(|position| match position {
                Position::Attribute { attribute } => Some(attribute.clone()),
                Position::Constant { .. } => None,
            })
            .collect();
        // Each collection pattern has the same subject.
        let mut seen = std::collections::HashSet::new();
        attributes.retain(|attribute| seen.insert(attribute.clone()));
        let project =
            plan.add(Operator::Project(ProjectOp { attributes }), vec![]);
        let serializer =
            plan.add(Operator::Serializer(self.serializer), self.origin);
        plan.connect(tuples, project);
        plan.connect(project, serializer);
        serializer
    }
}

/// Adds a Join with `left` as Left input and the parent side as Right
/// input, and returns the Join.
fn add_join(plan: &mut Plan, left: NodeIndex, join: Join) -> NodeIndex {
    let parent = add_source(plan, join.source, join.source_origin);
    let rename = plan.add(Operator::Rename(join.rename), vec![]);
    plan.connect(parent, rename);
    let right = plan.add(Operator::Extend(join.keys), vec![]);
    plan.connect(rename, right);
    let joined = plan.add(Operator::Join(join.join), join.origin);
    plan.connect_as(left, joined, InputRole::Left);
    plan.connect_as(right, joined, InputRole::Right);
    joined
}

/// Adds a Read, its Iterate and the operators after it, and returns the
/// last.
fn add_source(
    plan: &mut Plan,
    source: Source,
    origin: Vec<String>,
) -> NodeIndex {
    let read = plan.add(Operator::Read(Box::new(source.read)), origin.clone());
    let mut last =
        plan.add(Operator::Iterate(Box::new(source.iterate)), origin);
    plan.connect(read, last);
    for then in source.then {
        last = match then {
            Then::Operator(operator, origin) => {
                let next = plan.add(operator, origin);
                plan.connect(last, next);
                next
            }
            Then::Join {
                join,
                right,
                right_origin,
                origin,
            } => {
                let right = add_source(plan, *right, right_origin);
                let joined = plan.add(Operator::Join(join), origin);
                plan.connect_as(last, joined, InputRole::Left);
                plan.connect_as(right, joined, InputRole::Right);
                joined
            }
        };
    }
    last
}

/// What a triples map reads, and the context of its term maps, whose fresh
/// blank nodes take a view's iteration index as their index.
fn context<'a>(
    mapping: &'a Mapping,
    triples_map: NamedOrBlankNodeRef<'a>,
    prefix: &'static str,
) -> Result<(Context, Result<Logical<'a>, Error>), Vec<Error>> {
    let logical = Logical::new(mapping, triples_map);
    let mut context =
        Context::new(mapping, triples_map, prefix).map_err(|e| vec![e])?;
    if let Ok(Logical::View(view)) = &logical {
        context.index = view
            .index()
            .iter()
            .map(|attribute| format!("{prefix}{attribute}"))
            .collect();
    }
    Ok((context, logical))
}

/// The one subject map of a triples map.
pub fn subject_map<'a>(
    mapping: &'a Mapping,
    triples_map: NamedOrBlankNodeRef<'a>,
) -> Result<NamedOrBlankNodeRef<'a>, Error> {
    let error = |message: String| {
        Error::new(ErrorKind::Mapping, "subject-maps", message)
            .at(mapping.origin(triples_map))
    };
    match mapping.objects(triples_map, vocab::SUBJECT_MAP).as_slice() {
        [subject_map] => as_node(*subject_map)
            .ok_or_else(|| error("a subject map is a node".into())),
        subject_maps => Err(error(format!(
            "a triples map has one subject map, not {}",
            subject_maps.len()
        ))),
    }
}

/// Checks the subject map, its graph maps and the source of a triples map
/// without predicate-object maps that gives no branch, so that a feature
/// they use, or an error in a logical view, is reported rather than dropped.
pub fn check_subject_map(
    mapping: &Mapping,
    triples_map: NamedOrBlankNodeRef<'_>,
) -> Result<(), Error> {
    let map = subject_map(mapping, triples_map)?;
    let mut context = Context::new(mapping, triples_map, "")?;
    expression(mapping, map, Role::Subject, &mut context)?;
    for graph_map in graph_maps(mapping, map)? {
        expression(mapping, graph_map, Role::Graph, &mut context)?;
    }
    Logical::new(mapping, triples_map)?
        .source(mapping, &context)
        .map(|_| ())
}

/// Whether a triples map without predicate-object maps, not even in its
/// copies, has a gather map as subject map, whose collections it generates.
pub fn has_collections(
    mapping: &Mapping,
    triples_map: NamedOrBlankNodeRef<'_>,
) -> bool {
    subject_map(mapping, triples_map)
        .is_ok_and(|map| mapping.object(map, vocab::GATHER).is_some())
        && !mapping.has_copies(triples_map)
}

/// The graph maps of a subject map, which only a triples map without
/// predicate-object maps keeps in the normal form, sorted, since the normal
/// form has no order.
fn graph_maps<'a>(
    mapping: &'a Mapping,
    map: NamedOrBlankNodeRef<'a>,
) -> Result<Vec<NamedOrBlankNodeRef<'a>>, Error> {
    let mut graph_maps = mapping
        .objects(map, vocab::GRAPH_MAP)
        .into_iter()
        .map(|graph_map| {
            as_node(graph_map).ok_or_else(|| {
                Error::new(
                    ErrorKind::Mapping,
                    "graph-map",
                    "a graph map is a node".into(),
                )
                .at(mapping.origin(map))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    graph_maps.sort_by_cached_key(|graph_map| mapping.origin(*graph_map));
    Ok(graph_maps)
}

/// Translates a normalized triples map: one subject map and one
/// predicate-object map with one predicate map, one object map and at most
/// one graph map. Every error of its term maps and its sources is reported.
pub fn translate(
    mapping: &Mapping,
    triples_map: NamedOrBlankNodeRef<'_>,
) -> Result<Branch, Vec<Error>> {
    let tm_origin = mapping.origin(triples_map);
    let subject_map = subject_map(mapping, triples_map).map_err(|e| vec![e])?;
    // The normalizer splits each predicate-object map with a predicate map
    // and an object map until each of them is single.
    let pom = mapping.node(triples_map, vocab::PREDICATE_OBJECT_MAP);
    let (pom, predicate_map, object_map) = pom
        .and_then(|pom| {
            Some((
                pom,
                mapping.node(pom, vocab::PREDICATE_MAP)?,
                mapping.node(pom, vocab::OBJECT_MAP)?,
            ))
        })
        .ok_or_else(|| {
            vec![Error::new(
                ErrorKind::Mapping,
                "predicate-object-map",
                "a predicate-object map has a predicate map and an object map"
                    .into(),
            )
            .at(mapping.origin(pom.unwrap_or(triples_map)))]
        })?;
    // A constant default graph is the absent graph of a quad pattern.
    let graph_node = mapping.node(pom, vocab::GRAPH_MAP);
    let graph_map = graph_node.filter(|map| {
        mapping.object(*map, vocab::CONSTANT)
            != Some(vocab::DEFAULT_GRAPH.into())
    });
    let parent = match mapping
        .only_one(object_map, vocab::PARENT_TRIPLES_MAP)
        .map_err(|e| vec![e])?
    {
        Some(parent) => Some(as_node(parent).ok_or_else(|| {
            vec![Error::new(
                ErrorKind::Mapping,
                "parent-triples-map",
                "a parent triples map is a node".into(),
            )
            .at(mapping.origin(object_map))]
        })?),
        None => None,
    };
    let mut maps = vec![
        ("subject", Role::Subject, subject_map),
        ("predicate", Role::Predicate, predicate_map),
    ];
    if parent.is_none() {
        maps.push(("object", Role::Object, object_map));
    }
    if let Some(graph_map) = graph_map {
        maps.push(("graph", Role::Graph, graph_map));
    }

    let (mut context, logical) = context(mapping, triples_map, "")?;
    let pom_origin = mapping.origin(pom);
    let mut pairs = Vec::new();
    let mut errors = Vec::new();
    // the default graph binds no attribute, but its map is checked and
    // routes to its logical targets as any graph map does
    if let Some(default_graph) = graph_node.filter(|_| graph_map.is_none()) {
        if let Err(error) =
            expression(mapping, default_graph, Role::Graph, &mut context)
        {
            errors.push(error);
        }
    }
    for (attribute, role, map) in &maps {
        match expression(mapping, *map, *role, &mut context) {
            Ok(expression) => {
                let mut origin = vec![tm_origin.clone()];
                if *role != Role::Subject {
                    origin.push(pom_origin.clone());
                }
                origin.push(mapping.origin(*map));
                // A shortcut's term map has its holder as origin.
                origin.dedup();
                pairs.push(ExtendPair {
                    attribute: attribute.to_string(),
                    expression,
                    origin,
                });
            }
            Err(error) => errors.push(error),
        }
    }
    let join = match parent {
        Some(parent) => {
            match parent_side(mapping, object_map, parent, &mut context, "") {
                Ok(side) => {
                    pairs.extend(side.child_keys);
                    let origin = vec![
                        tm_origin.clone(),
                        pom_origin.clone(),
                        mapping.origin(object_map),
                        side.subject_origin,
                    ];
                    let object = ExtendOp {
                        pairs: vec![ExtendPair {
                            attribute: "object".into(),
                            expression: side.subject,
                            origin,
                        }],
                    };
                    Some((side.join, object))
                }
                Err(found) => {
                    errors.extend(found);
                    None
                }
            }
        }
        None => None,
    };
    let tail = tail(
        mapping,
        context,
        logical,
        errors,
        join.as_ref(),
        &pom_origin,
    )?;
    let attribute = |name: &str| Position::Attribute {
        attribute: name.into(),
    };
    let pattern = QuadPattern {
        subject: attribute("subject"),
        predicate: attribute("predicate"),
        object: attribute("object"),
        graph: graph_map.map(|_| attribute("graph")),
        origin: vec![tm_origin.clone(), pom_origin],
    };
    Ok(Branch {
        source: tail.source,
        source_origin: tail.source_origin,
        nest_keys: tail.nest_keys,
        nests: tail.nests,
        extend: ExtendOp { pairs },
        join,
        serializer: SerializerOp {
            patterns: vec![pattern],
            collections: vec![],
        },
        origin: vec![tm_origin],
        targets: tail.targets,
    })
}

/// Translates a triples map without predicate-object maps, not even in its
/// copies, whose subject map is a gather map: its collections reach the
/// Target without a triple, in the graphs of the subject map's graph maps, or
/// else in the default graph, as RMLTC-CC-0004-SM2 expects although RML-Core
/// gives such a triples map no triples.
pub fn collections(
    mapping: &Mapping,
    triples_map: NamedOrBlankNodeRef<'_>,
) -> Result<Branch, Vec<Error>> {
    let tm_origin = mapping.origin(triples_map);
    let map = subject_map(mapping, triples_map).map_err(|e| vec![e])?;
    let map_origin = mapping.origin(map);
    let graph_maps = graph_maps(mapping, map).map_err(|e| vec![e])?;
    let (mut context, logical) = context(mapping, triples_map, "")?;
    let mut pairs = Vec::new();
    let mut errors = Vec::new();
    let mut origin = vec![tm_origin.clone(), map_origin.clone()];
    // A shortcut's term map has its holder as origin.
    origin.dedup();
    match expression(mapping, map, Role::Subject, &mut context) {
        Ok(expression) => pairs.push(ExtendPair {
            attribute: "subject".into(),
            expression,
            origin: origin.clone(),
        }),
        Err(error) => errors.push(error),
    }
    // One collection pattern per graph, with its graph map as origin: graph
    // maps with equal expressions bind one attribute, and a constant default
    // graph is the absent graph of a pattern, as no graph map is.
    let mut graphs: Vec<(Option<String>, Option<String>)> = Vec::new();
    let mut bound: Vec<(Expression, String)> = Vec::new();
    for graph_map in graph_maps {
        let graph_origin = mapping.origin(graph_map);
        let graph =
            match expression(mapping, graph_map, Role::Graph, &mut context) {
                Ok(_)
                    if mapping.object(graph_map, vocab::CONSTANT)
                        == Some(vocab::DEFAULT_GRAPH.into()) =>
                {
                    None
                }
                Ok(expression) => {
                    match bound.iter().find(|(known, _)| *known == expression) {
                        Some((_, attribute)) => Some(attribute.clone()),
                        None => {
                            let attribute = format!("graph:{}", bound.len());
                            pairs.push(ExtendPair {
                                attribute: attribute.clone(),
                                expression: expression.clone(),
                                origin: vec![
                                    tm_origin.clone(),
                                    graph_origin.clone(),
                                ],
                            });
                            bound.push((expression, attribute.clone()));
                            Some(attribute)
                        }
                    }
                }
                Err(error) => {
                    errors.push(error);
                    continue;
                }
            };
        if graphs.iter().all(|(known, _)| *known != graph) {
            graphs.push((graph, Some(graph_origin)));
        }
    }
    if graphs.is_empty() {
        graphs.push((None, None));
    }
    let tail = tail(mapping, context, logical, errors, None, &map_origin)?;
    let attribute = |name: String| Position::Attribute { attribute: name };
    let collections = graphs
        .into_iter()
        .map(|(graph, graph_origin)| CollectionPattern {
            subject: attribute("subject".into()),
            graph: graph.map(attribute),
            origin: origin.iter().cloned().chain(graph_origin).collect(),
        })
        .collect();
    Ok(Branch {
        source: tail.source,
        source_origin: tail.source_origin,
        nest_keys: tail.nest_keys,
        nests: tail.nests,
        extend: ExtendOp { pairs },
        join: None,
        serializer: SerializerOp {
            patterns: vec![],
            collections,
        },
        origin: vec![tm_origin],
        targets: tail.targets,
    })
}

/// What a branch reads and where it writes, once its term maps are read:
/// its source, the Nest Joins of the referencing members of its gather maps,
/// and the Targets of its term maps.
struct Tail {
    source: Source,
    source_origin: Vec<String>,
    nest_keys: ExtendOp,
    nests: Vec<Join>,
    targets: Vec<TargetOp>,
}

/// The [`Tail`] of a branch whose term maps `context` read, with the errors
/// found so far; `join` is the branch's referencing object map, and a join
/// over a stream is reported at `origin`.
fn tail(
    mapping: &Mapping,
    mut context: Context,
    logical: Result<Logical<'_>, Error>,
    mut errors: Vec<Error>,
    join: Option<&(Join, ExtendOp)>,
    origin: &str,
) -> Result<Tail, Vec<Error>> {
    // Each referencing member of a gather map gets a Nest Join, whose child
    // keys an Extend before it binds.
    let mut nest_keys = Vec::new();
    let mut nests = Vec::new();
    let members = std::mem::take(&mut context.nests);
    for (i, member) in members.into_iter().enumerate() {
        let key_prefix = format!("nest:{i}:");
        match parent_side(
            mapping,
            member.member.as_ref(),
            member.parent.as_ref(),
            &mut context,
            &key_prefix,
        ) {
            Ok(mut side) => {
                nest_keys.extend(side.child_keys);
                let from = format!("{PARENT}subject");
                side.join.keys.pairs.push(ExtendPair {
                    attribute: from.clone(),
                    expression: side.subject,
                    origin: vec![
                        mapping.origin(member.member.as_ref()),
                        side.subject_origin,
                    ],
                });
                side.join.join.kind = JoinKind::Nest;
                side.join.join.order = side.index;
                side.join.join.nest = Some(Nest {
                    into: member.attribute,
                    from,
                });
                nests.push(side.join);
            }
            Err(found) => errors.extend(found),
        }
    }
    // A join's triple goes to the targets of the child's term maps only:
    // the parent's subject map was read in a context of its own (S9).
    let mut targets = Vec::new();
    for target in &context.targets {
        match crate::target::target(mapping, target.as_ref()) {
            Ok(target) => targets.push(target),
            Err(error) => errors.push(error),
        }
    }
    // The normal form has no order.
    targets.sort_by_cached_key(|target| format!("{target:?}"));
    // Two logical targets with equal descriptions are one Target.
    targets.dedup();
    let (source, source_origin) =
        match logical.and_then(|logical| logical.source(mapping, &context)) {
            Ok(source) if errors.is_empty() => source,
            Ok(_) => return Err(errors),
            Err(error) => {
                errors.push(error);
                return Err(errors);
            }
        };
    let unbounded = |join: &Join| {
        !source.read.access.bounded() || !join.source.read.access.bounded()
    };
    if join.is_some_and(|(join, _)| unbounded(join))
        || nests.iter().any(unbounded)
    {
        return Err(vec![Error::new(
            ErrorKind::Unsupported,
            "unbounded-join",
            "a referencing object map over a Kafka or WebSocket source: \
             joins of streams are deferred"
                .into(),
        )
        .at(origin.to_string())]);
    }
    Ok(Tail {
        source,
        source_origin,
        nest_keys: ExtendOp { pairs: nest_keys },
        nests,
        targets,
    })
}

/// The parent side of a join of a referencing object map, which is an
/// object map or a member of a gather map.
struct ParentSide {
    /// An Inner Join, with the parent keys in its Right Extend.
    join: Join,
    /// The child keys, which the child's Extend binds.
    child_keys: Vec<ExtendPair>,
    /// The parent subject map's expression, and its origin.
    subject: Expression,
    subject_origin: String,
    /// The parent's iteration index, which orders its matches.
    index: Vec<String>,
}

/// The parent side of the referencing object map `map`:
/// one pair of keys per join condition, the child's named
/// `<key_prefix>key:<i>`,
/// and the parent subject map's expression,
/// with the parent's base IRI and its fresh blank nodes indexed by the
/// parent's iteration index (Algorithm 1).
/// A join condition's maps are expression maps of any kind, and the Join
/// compares their values as SPARQL's `=` does (S5).
fn parent_side(
    mapping: &Mapping,
    map: NamedOrBlankNodeRef<'_>,
    parent: NamedOrBlankNodeRef<'_>,
    child: &mut Context,
    key_prefix: &str,
) -> Result<ParentSide, Vec<Error>> {
    let rom_origin = mapping.origin(map);
    let unsupported = |node, message| {
        Error::new(ErrorKind::Unsupported, "feature", message)
            .at(mapping.origin(node))
    };
    let mapping_error = |node, message: String| {
        Error::new(ErrorKind::Mapping, "join-condition", message)
            .at(mapping.origin(node))
    };
    check_parent(mapping, map, parent).map_err(|error| vec![error])?;
    let mut errors = Vec::new();
    if let Err(message) = mapping.only_known_properties(
        map,
        &[vocab::PARENT_TRIPLES_MAP, vocab::JOIN_CONDITION],
    ) {
        errors.push(unsupported(map, message));
    }
    let (mut parent_context, logical) = context(mapping, parent, PARENT)?;
    let object = subject_map(mapping, parent)
        .map_err(|error| vec![error])
        .and_then(|map| {
            expression(mapping, map, Role::Subject, &mut parent_context)
                .map(|expression| (map, expression))
                .map_err(|error| vec![error])
        });
    // Each join condition as its child and parent expressions, sorted, since
    // the normal form has no order.
    let mut conditions = Vec::new();
    for condition in mapping.objects(map, vocab::JOIN_CONDITION) {
        let Some(condition) = as_node(condition) else {
            errors
                .push(mapping_error(map, "a join condition is a node".into()));
            continue;
        };
        if let Err(message) = mapping.only_known_properties(
            condition,
            &[vocab::CHILD_MAP, vocab::PARENT_MAP],
        ) {
            errors.push(unsupported(condition, message));
            continue;
        }
        let key = |property, context: &mut Context| match mapping
            .objects(condition, property)
            .as_slice()
        {
            [map] => match as_node(*map) {
                Some(map) => expression(mapping, map, Role::Key, context)
                    .map(|expression| (expression, mapping.origin(map))),
                None => Err(mapping_error(
                    condition,
                    format!("a {property} is a node"),
                )),
            },
            maps => Err(mapping_error(
                condition,
                format!(
                    "a join condition has one {property}, not {}",
                    maps.len()
                ),
            )),
        };
        match (
            key(vocab::CHILD_MAP, child),
            key(vocab::PARENT_MAP, &mut parent_context),
        ) {
            (Ok(child), Ok(parent)) => {
                conditions.push((child, parent, mapping.origin(condition)))
            }
            (child, parent) => {
                errors.extend(child.err());
                errors.extend(parent.err());
            }
        }
    }
    // Over an effectively equal source, same-source-joins inlined the parent
    // subject map; over another one, a join condition is required (S1, core
    // joinconditions.md:62).
    if mapping.objects(map, vocab::JOIN_CONDITION).is_empty() {
        errors.push(mapping_error(
            map,
            "a referencing object map has a join condition unless every \
             triples map that uses it reads a logical source effectively \
             equal to its parent's"
                .into(),
        ));
    }
    // The parent's source is checked here only, if the parent has no
    // predicate-object map of its own.
    let source =
        logical.and_then(|logical| logical.source(mapping, &parent_context));
    let ((parent_map, object), (source, source_origin)) = match (object, source)
    {
        (Ok(object), Ok(source)) if errors.is_empty() => (object, source),
        (object, source) => {
            errors.extend(object.err().into_iter().flatten());
            errors.extend(source.err());
            return Err(errors);
        }
    };
    conditions.sort_by_cached_key(|condition| format!("{condition:?}"));
    let mut child_keys = Vec::new();
    let mut parent_keys = Vec::new();
    let mut pairs = Vec::new();
    for (i, ((child, child_origin), (parent, parent_origin), origin)) in
        conditions.into_iter().enumerate()
    {
        // A shortcut's map has its join condition as origin.
        let origins = |map_origin: String| {
            let mut origins = vec![origin.clone(), map_origin];
            origins.dedup();
            origins
        };
        let left = format!("{key_prefix}key:{i}");
        let right = format!("{PARENT}key:{i}");
        child_keys.push(ExtendPair {
            attribute: left.clone(),
            expression: child,
            origin: origins(child_origin),
        });
        parent_keys.push(ExtendPair {
            attribute: right.clone(),
            expression: parent,
            origin: origins(parent_origin),
        });
        pairs.push(JoinPair { left, right });
    }
    let rename = RenameOp {
        pairs: source
            .renamed
            .iter()
            .map(|attribute| RenamePair {
                from: attribute.clone(),
                to: format!("{PARENT}{attribute}"),
            })
            .collect(),
    };
    Ok(ParentSide {
        join: Join {
            source,
            source_origin,
            rename,
            keys: ExtendOp { pairs: parent_keys },
            join: JoinOp {
                kind: JoinKind::Inner,
                pairs,
                ordinal: None,
                order: vec![],
                nest: None,
            },
            origin: vec![rom_origin],
        },
        child_keys,
        subject: object,
        subject_origin: mapping.origin(parent_map),
        index: parent_context.index,
    })
}
