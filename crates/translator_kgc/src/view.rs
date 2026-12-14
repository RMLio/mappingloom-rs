//! Logical views (RML-LV): after the Read and the Iterate of the logical
//! source a view is on, one Iterate per field, which expands the record into
//! the view's rows.
//!
//! The attributes of a view are named after its depth `d`, the number of
//! views it is on: `v0:<it>` is the record of a view on a logical source,
//! `v{d}:{path}` a field's result and `v{d}:{path}.#` its index, so that the
//! fields of a view on a view never meet those of the view it is on. The
//! attributes of the `n`-th join of the views being translated start with
//! `j{n}:`.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use algemaploom_plan::{
    Encoding, Expression, ExtendOp, ExtendPair, Field, IterateOp, JoinKind,
    JoinOp, JoinPair, NumberOp, Operator, Piece, ProjectOp, RenameOp,
    RenamePair,
};
use oxigraph::model::{NamedNodeRef, NamedOrBlankNodeRef, TermRef};

use crate::mapping::{as_node, string, text, Mapping};
use crate::source::{logical_source, single_valued, Source, Then};
use crate::term_map::{
    base_iri, conditions, constant_term, function, guard, parse_template,
    Context, Role,
};
use crate::{vocab, Error, ErrorKind};

/// The index key of a view: the position of its record, or of the row of
/// the view it is on.
const INDEX: &str = "#";

/// The attribute of the record of a view on a logical source.
const RECORD: &str = "v0:<it>";

/// A logical view, translated up to its rows.
pub struct View {
    /// The Read and Iterate of the logical source under the views, and the
    /// operators of their fields.
    source: Source,
    /// The origin of the logical source under the views.
    source_origin: String,
    depth: usize,
    /// Each key that a reference may read (`#`, an expression field's path,
    /// a field path with `.#`), with the attribute of its values.
    keys: BTreeMap<String, String>,
    /// The attributes of the iteration index of the rows: `#` and the index
    /// of each field, of this view and of the views it is on.
    index: Vec<String>,
    /// Whether the view gives at most one row per record: its fields are
    /// single-valued.
    one_row: bool,
    /// The `#` of each view on a view, numbered only if a reference reads it.
    numbers: Vec<Number>,
    origin: String,
    /// Whether an IRI generated in the view, or in a view it is on or joins,
    /// takes the base IRI of the triples map that reads it.
    reads_base_iri: bool,
}

/// The views being translated, outermost first, which a view can't read
/// again, the number of joins so far, which names each join's attributes,
/// and the base IRI of the triples map that reads the views.
#[derive(Default)]
struct Walk {
    views: Vec<String>,
    joins: usize,
    base_iri: Option<String>,
}

/// The `#` of a view on a view: a Number at position `at` of the operators,
/// before the view's fields.
struct Number {
    at: usize,
    op: NumberOp,
    origin: String,
    read: bool,
}

/// What the fields under a field read: the result of their parent field (the
/// view's record at the top), with the Iterate that bound it, the query
/// language of its node and whether it has nodes, or the rows of the view a
/// view is on.
enum Parent<'a> {
    Node {
        attribute: String,
        /// The position of the Iterate among the operators; none for the
        /// Iterate on the documents.
        binder: Option<usize>,
        language: Option<NamedNodeRef<'a>>,
        nodes: bool,
        /// Whether the parent is an expression field.
        expression: bool,
    },
    Rows,
}

impl View {
    /// Translates the logical view `view` and the views it is on, for a
    /// triples map with base IRI `base_iri`, which the IRIs generated in the
    /// views take.
    pub fn new(
        mapping: &Mapping,
        view: NamedOrBlankNodeRef<'_>,
        base_iri: Option<String>,
    ) -> Result<Self, Error> {
        let mut walk = Walk {
            base_iri,
            ..Walk::default()
        };
        Self::on(mapping, view, &mut walk)
    }

    /// An error if the view generates IRIs that take a base IRI and the
    /// triples maps that read it, directly or through the views on it or
    /// joining it, have different base IRIs: each would give the view other
    /// values.
    pub fn base_iri_conflict(
        &self,
        mapping: &Mapping,
        view: NamedOrBlankNodeRef<'_>,
    ) -> Option<Error> {
        if !self.reads_base_iri {
            return None;
        }
        let mut bases = BTreeSet::new();
        let mut seen = HashSet::new();
        let mut todo = vec![view];
        while let Some(view) = todo.pop() {
            if !seen.insert(view) {
                continue;
            }
            for triples_map in mapping.triples_maps() {
                if mapping.node(triples_map, vocab::LOGICAL_SOURCE)
                    == Some(view)
                {
                    // an invalid base IRI is reported with its triples map
                    if let Ok(base) = base_iri(mapping, triples_map) {
                        bases.insert(base);
                    }
                }
            }
            for other in mapping.views() {
                let joins = [vocab::LEFT_JOIN, vocab::INNER_JOIN]
                    .into_iter()
                    .flat_map(|join| mapping.objects(other, join))
                    .filter_map(as_node)
                    .any(|join| {
                        mapping.node(join, vocab::PARENT_LOGICAL_VIEW)
                            == Some(view)
                    });
                if joins || mapping.node(other, vocab::VIEW_ON) == Some(view) {
                    todo.push(other);
                }
            }
        }
        (bases.len() > 1).then(|| {
            Error::new(
                ErrorKind::Mapping,
                "view-base-iri",
                "a logical view that generates IRIs is read by triples maps \
                 with different base IRIs"
                    .into(),
            )
            .at(self.origin.clone())
        })
    }

    /// The attributes of the iteration index of the view's rows.
    pub fn index(&self) -> &[String] {
        &self.index
    }

    /// The view's rows with each query of a triples map bound to its
    /// attribute, which keep only those attributes and the iteration index,
    /// and the origin of the logical source under the views.
    /// A query that is no key of the view is a mapping error
    /// (RMLLVTC0005a–c).
    pub fn source(
        mut self,
        queries: &BTreeMap<String, String>,
    ) -> Result<(Source, Vec<String>), Error> {
        let mut pairs = Vec::new();
        for (query, attribute) in queries {
            let Some(key) = self.key(query) else {
                return Err(Error::new(
                    ErrorKind::Mapping,
                    "view-key",
                    format!("the logical view has no key {query}"),
                )
                .at(self.origin));
            };
            pairs.push(ExtendPair {
                attribute: attribute.clone(),
                expression: Expression::Reference { attribute: key },
                origin: vec![],
            });
        }
        self.place_numbers()?;
        let origin = vec![self.origin.clone()];
        if !pairs.is_empty() {
            self.source.then.push(Then::Operator(
                Operator::Extend(ExtendOp { pairs }),
                origin.clone(),
            ));
        }
        let mut attributes: Vec<String> = queries.values().cloned().collect();
        attributes.extend(self.index.iter().cloned());
        self.source.then.push(Then::Operator(
            Operator::Project(ProjectOp { attributes }),
            origin,
        ));
        self.source.renamed = self.index;
        Ok((self.source, vec![self.source_origin]))
    }

    fn on(
        mapping: &Mapping,
        view: NamedOrBlankNodeRef<'_>,
        walk: &mut Walk,
    ) -> Result<Self, Error> {
        let origin = mapping.origin(view);
        let error = |kind, message: &str| {
            Error::new(kind, "view", message.into()).at(origin.clone())
        };
        if walk.views.contains(&origin) {
            return Err(error(
                ErrorKind::Mapping,
                "a logical view reads itself, through the views it is on or joins",
            ));
        }
        walk.views.push(origin.clone());
        mapping
            .only_known_properties(
                view,
                &[
                    vocab::VIEW_ON,
                    vocab::FIELD,
                    vocab::LEFT_JOIN,
                    vocab::INNER_JOIN,
                    // annotations leave the output unchanged (RML-LV)
                    vocab::STRUCTURAL_ANNOTATION,
                ],
            )
            .map_err(|message| error(ErrorKind::Unsupported, &message))?;
        if mapping.objects(view, vocab::FIELD).is_empty() {
            return Err(error(
                ErrorKind::Mapping,
                "a logical view has a field",
            ));
        }
        let on = mapping
            .only_one(view, vocab::VIEW_ON)?
            .and_then(as_node)
            .ok_or_else(|| {
                error(
                    ErrorKind::Mapping,
                    "a logical view is on a logical source or view",
                )
            })?;
        let (mut this, parent, inner_keys) =
            if mapping.object(on, vocab::VIEW_ON).is_some() {
                let mut inner = Self::on(mapping, on, walk)?;
                inner.depth += 1;
                // The # of a view on a view is the position of the inner
                // view's row, which is its record's if it has one row each.
                let index = if inner.one_row {
                    inner.keys[INDEX].clone()
                } else {
                    let number = format!("v{}:#", inner.depth);
                    inner.numbers.push(Number {
                        at: inner.source.then.len(),
                        op: NumberOp {
                            attribute: number.clone(),
                            order: inner.index.clone(),
                        },
                        origin: origin.clone(),
                        read: false,
                    });
                    number
                };
                let keys = BTreeMap::from([(INDEX.into(), index)]);
                let inner_keys = std::mem::replace(&mut inner.keys, keys);
                inner.origin = origin;
                (inner, Parent::Rows, inner_keys)
            } else {
                let (mut source, language) = logical_source(mapping, on)?;
                source.iterate.bound = Some(RECORD.into());
                let this = View {
                    source,
                    source_origin: mapping.origin(on),
                    depth: 0,
                    keys: BTreeMap::from([(INDEX.into(), INDEX.into())]),
                    index: vec![INDEX.into()],
                    one_row: true,
                    numbers: Vec::new(),
                    origin,
                    reads_base_iri: false,
                };
                let parent = Parent::Node {
                    attribute: RECORD.into(),
                    binder: None,
                    language: Some(language),
                    nodes: true,
                    expression: false,
                };
                (this, parent, BTreeMap::new())
            };
        Fields {
            mapping,
            base_iri: walk.base_iri.clone(),
            inner_keys,
            fields: Vec::new(),
        }
        .add(&mut this, view, "", &parent)?;
        this.joins(mapping, view, walk)?;
        walk.views.pop();
        Ok(this)
    }

    /// Joins the rows with those of the parent view of each of the view's
    /// joins, in the order of the joins' origins. The child maps of all
    /// joins read the view's own keys, in one Extend before the first Join.
    fn joins(
        &mut self,
        mapping: &Mapping,
        view: NamedOrBlankNodeRef<'_>,
        walk: &mut Walk,
    ) -> Result<(), Error> {
        let mut joins = Vec::new();
        for (property, kind) in [
            (vocab::LEFT_JOIN, JoinKind::LeftOuter),
            (vocab::INNER_JOIN, JoinKind::Inner),
        ] {
            for join in mapping.objects(view, property) {
                let join = as_node(join).ok_or_else(|| {
                    Error::new(
                        ErrorKind::Mapping,
                        "view",
                        "a join is a node".into(),
                    )
                    .at(self.origin.clone())
                })?;
                joins.push((mapping.origin(join), join, kind));
            }
        }
        joins.sort_by(|(a, ..), (b, ..)| a.cmp(b));
        let mut lefts = Vec::new();
        let mut prepared = Vec::new();
        for (origin, join, kind) in joins {
            let prefix = format!("j{}:", walk.joins);
            walk.joins += 1;
            let conditions = join_conditions(mapping, join, &origin)?;
            for (i, (child, _)) in conditions.iter().enumerate() {
                lefts.push(ExtendPair {
                    attribute: format!("{prefix}child:{i}"),
                    expression: self.expression(mapping, *child)?,
                    origin: vec![mapping.origin(*child)],
                });
            }
            prepared.push((origin, join, kind, prefix, conditions));
        }
        if !lefts.is_empty() {
            self.source.then.push(Then::Operator(
                Operator::Extend(ExtendOp { pairs: lefts }),
                vec![self.origin.clone()],
            ));
        }
        for (origin, join, kind, prefix, conditions) in prepared {
            self.join(mapping, join, kind, &prefix, &conditions, origin, walk)?;
        }
        Ok(())
    }

    /// Joins the rows with those of a join's parent view (RML-LV
    /// `rml:leftJoin`, `rml:innerJoin`): the parent side binds the parent map
    /// of each join condition and each of the join's fields, a key of this
    /// view whose index is the rank of the parent row among the row's
    /// matches (RMLLVTC0006f). Every attribute of the join starts with
    /// `prefix`, unique among the joins of the views being translated.
    #[allow(clippy::too_many_arguments)]
    fn join(
        &mut self,
        mapping: &Mapping,
        join: NamedOrBlankNodeRef<'_>,
        kind: JoinKind,
        prefix: &str,
        conditions: &[(NamedOrBlankNodeRef<'_>, NamedOrBlankNodeRef<'_>)],
        origin: String,
        walk: &mut Walk,
    ) -> Result<(), Error> {
        let error = |kind, code, message: String| {
            Error::new(kind, code, message).at(origin.clone())
        };
        let parent = mapping
            .node(join, vocab::PARENT_LOGICAL_VIEW)
            .filter(|parent| mapping.object(*parent, vocab::VIEW_ON).is_some())
            .ok_or_else(|| {
                error(
                    ErrorKind::Mapping,
                    "view",
                    "a join has a logical view as its parent".into(),
                )
            })?;
        let mut parent = View::on(mapping, parent, walk)?;
        self.reads_base_iri |= parent.reads_base_iri;
        if !self.source.read.access.bounded()
            || !parent.source.read.access.bounded()
        {
            return Err(error(
                ErrorKind::Unsupported,
                "unbounded-join",
                "a view join over a Kafka or WebSocket source: joins of \
                 streams are deferred"
                    .into(),
            ));
        }
        let ordinal = format!("{prefix}rank");
        let mut rights = Vec::new();
        let mut pairs = Vec::new();
        for (i, (_, parent_map)) in conditions.iter().enumerate() {
            let right = format!("{prefix}parent:{i}");
            rights.push(ExtendPair {
                attribute: right.clone(),
                expression: parent.expression(mapping, *parent_map)?,
                origin: vec![mapping.origin(*parent_map)],
            });
            pairs.push(JoinPair {
                left: format!("{prefix}child:{i}"),
                right,
            });
        }
        let mut fields = Vec::new();
        for field in mapping.objects(join, vocab::FIELD) {
            let field = as_node(field).ok_or_else(|| {
                error(ErrorKind::Mapping, "field", "a field is a node".into())
            })?;
            fields.push((field_name(mapping, field)?, field));
        }
        if fields.is_empty() {
            return Err(error(
                ErrorKind::Mapping,
                "view",
                "a join has a field".into(),
            ));
        }
        fields.sort_by(|(a, _), (b, _)| a.cmp(b));
        for (name, field) in fields {
            if mapping.object(field, vocab::FIELD).is_some() {
                return Err(error(
                    ErrorKind::Mapping,
                    "field",
                    format!(
                        "the join's field {name} is a leaf expression field"
                    ),
                ));
            }
            mapping
                .only_known_properties(
                    field,
                    &[
                        vocab::FIELD_NAME,
                        vocab::REFERENCE,
                        vocab::TEMPLATE,
                        vocab::CONSTANT,
                    ],
                )
                .map_err(|message| {
                    error(ErrorKind::Unsupported, "field", message)
                })?;
            // RMLLVTC0009b, 0009c: a join's field meets a field of the view
            // or of another join, each of which has an index.
            if self.keys.contains_key(&format!("{name}.#")) {
                return Err(error(
                    ErrorKind::Mapping,
                    "field-name",
                    format!("the view already has a field named {name}"),
                ));
            }
            let attribute = format!("{prefix}field:{name}");
            rights.push(ExtendPair {
                attribute: attribute.clone(),
                expression: parent.expression(mapping, field)?,
                origin: vec![mapping.origin(field)],
            });
            self.keys.insert(name.clone(), attribute);
            self.keys.insert(format!("{name}.#"), ordinal.clone());
        }
        // The parent's rows, with the keys of the join and the attributes of
        // its iteration index, renamed apart from this view's.
        parent.place_numbers()?;
        let join_origin = vec![origin.clone()];
        let mut attributes: Vec<String> =
            rights.iter().map(|pair| pair.attribute.clone()).collect();
        attributes.extend(parent.index.iter().cloned());
        let order: Vec<String> = parent
            .index
            .iter()
            .map(|attribute| format!("{prefix}{attribute}"))
            .collect();
        let rename = RenameOp {
            pairs: parent
                .index
                .iter()
                .zip(&order)
                .map(|(from, to)| RenamePair {
                    from: from.clone(),
                    to: to.clone(),
                })
                .collect(),
        };
        let then = &mut parent.source.then;
        then.push(Then::Operator(
            Operator::Extend(ExtendOp { pairs: rights }),
            join_origin.clone(),
        ));
        then.push(Then::Operator(
            Operator::Project(ProjectOp { attributes }),
            join_origin.clone(),
        ));
        then.push(Then::Operator(
            Operator::Rename(rename),
            join_origin.clone(),
        ));
        self.source.then.push(Then::Join {
            join: JoinOp {
                kind,
                pairs,
                ordinal: Some(ordinal.clone()),
                order,
                nest: None,
            },
            right: Box::new(parent.source),
            right_origin: vec![parent.source_origin],
            origin: join_origin,
        });
        self.index.push(ordinal);
        self.one_row = false;
        Ok(())
    }

    /// The expression of an expression map or field of the view: a
    /// reference to a key, a constant, or a template of keys.
    fn expression(
        &mut self,
        mapping: &Mapping,
        map: NamedOrBlankNodeRef<'_>,
    ) -> Result<Expression, Error> {
        let origin = mapping.origin(map);
        let error = |kind, code, message: String| {
            Error::new(kind, code, message).at(origin.clone())
        };
        let mut key = |key: &str| {
            self.key(key).ok_or_else(|| {
                error(
                    ErrorKind::Mapping,
                    "view-key",
                    format!("the logical view has no key {key}"),
                )
            })
        };
        let given = [
            vocab::REFERENCE,
            vocab::CONSTANT,
            vocab::TEMPLATE,
            vocab::FUNCTION_EXECUTION,
        ]
        .into_iter()
        .filter(|property| mapping.object(map, *property).is_some())
        .count();
        if given > 1 {
            return Err(error(
                ErrorKind::Mapping,
                "view",
                "a map of a view join has one reference, constant, template \
                 or function execution"
                    .into(),
            ));
        }
        if let Some(reference) = string(mapping.object(map, vocab::REFERENCE)) {
            return Ok(Expression::Reference {
                attribute: key(&reference)?,
            });
        }
        if let Some(constant) = mapping.object(map, vocab::CONSTANT) {
            return Ok(Expression::Constant {
                term: constant_term(constant, Role::Key).map_err(
                    |message| {
                        error(ErrorKind::Mapping, "invalid-constant", message)
                    },
                )?,
            });
        }
        if let Some(template) = string(mapping.object(map, vocab::TEMPLATE)) {
            let pieces = pieces(mapping, map, &template, key)?;
            return Ok(Expression::Template {
                pieces,
                encoding: Encoding::None,
            });
        }
        Err(
            if mapping.object(map, vocab::FUNCTION_EXECUTION).is_some() {
                error(
                ErrorKind::Unsupported,
                "view",
                "a function-valued map of a view join is not translated yet"
                    .into(),
            )
            } else {
                error(
                    ErrorKind::Mapping,
                    "no-expression",
                    "a map of a view join has a reference, a constant or a \
                 template"
                        .into(),
                )
            },
        )
    }

    /// The attribute of a key, which numbers the `#` it may be.
    fn key(&mut self, key: &str) -> Option<String> {
        let attribute = self.keys.get(key)?.clone();
        self.read(&attribute);
        Some(attribute)
    }

    fn read(&mut self, attribute: &str) {
        for number in &mut self.numbers {
            if number.op.attribute == attribute {
                number.read = true;
            }
        }
    }

    /// Adds the Numbers that a reference reads; a Number waits for the end
    /// of its input, so a view on a view over a stream can't read its `#`.
    fn place_numbers(&mut self) -> Result<(), Error> {
        let numbers = std::mem::take(&mut self.numbers);
        for number in numbers.into_iter().rev().filter(|number| number.read) {
            if !self.source.read.access.bounded() {
                return Err(Error::new(
                    ErrorKind::Unsupported,
                    "unbounded-index",
                    "the # of a view on a view over a Kafka or WebSocket \
                     source: it numbers the rows once they have all arrived"
                        .into(),
                )
                .at(number.origin));
            }
            self.source.then.insert(
                number.at,
                Then::Operator(
                    Operator::Number(number.op),
                    vec![number.origin],
                ),
            );
        }
        Ok(())
    }

    /// The Iterate at a position of the operators, or the one on the
    /// documents.
    fn iterate(&mut self, binder: Option<usize>) -> &mut IterateOp {
        match binder {
            None => &mut self.source.iterate,
            Some(at) => match &mut self.source.then[at] {
                Then::Operator(Operator::Iterate(iterate), _) => iterate,
                _ => unreachable!("a binder is an Iterate"),
            },
        }
    }
}

/// The child and parent map of each join condition of a view join, of which
/// it has one or more, in the order of the conditions' origins.
fn join_conditions<'m>(
    mapping: &'m Mapping,
    join: NamedOrBlankNodeRef<'m>,
    origin: &str,
) -> Result<Vec<(NamedOrBlankNodeRef<'m>, NamedOrBlankNodeRef<'m>)>, Error> {
    let error = |kind, message: String| {
        Error::new(kind, "view", message).at(origin.into())
    };
    mapping
        .only_known_properties(
            join,
            &[
                vocab::PARENT_LOGICAL_VIEW,
                vocab::JOIN_CONDITION,
                vocab::FIELD,
            ],
        )
        .map_err(|message| error(ErrorKind::Unsupported, message))?;
    let mut conditions = Vec::new();
    for condition in mapping.objects(join, vocab::JOIN_CONDITION) {
        let condition = as_node(condition).ok_or_else(|| {
            error(ErrorKind::Mapping, "a join condition is a node".into())
        })?;
        mapping
            .only_known_properties(
                condition,
                &[vocab::CHILD_MAP, vocab::PARENT_MAP],
            )
            .map_err(|message| error(ErrorKind::Unsupported, message))?;
        let map = |property| {
            mapping.node(condition, property).ok_or_else(|| {
                error(
                    ErrorKind::Mapping,
                    format!("a join condition has a {property}"),
                )
            })
        };
        conditions.push((
            mapping.origin(condition),
            map(vocab::CHILD_MAP)?,
            map(vocab::PARENT_MAP)?,
        ));
    }
    // as a referencing object map over another logical source (S15)
    if conditions.is_empty() {
        return Err(error(
            ErrorKind::Mapping,
            "a view join has a join condition".into(),
        ));
    }
    conditions.sort_by(|(a, ..), (b, ..)| a.cmp(b));
    Ok(conditions
        .into_iter()
        .map(|(_, child, parent)| (child, parent))
        .collect())
}

/// The pieces of `template`, the template of `map`, each query resolved to
/// an attribute.
fn pieces(
    mapping: &Mapping,
    map: NamedOrBlankNodeRef<'_>,
    template: &str,
    mut resolve: impl FnMut(&str) -> Result<String, Error>,
) -> Result<Vec<Piece>, Error> {
    let mut pieces = Vec::new();
    for piece in parse_template(template).map_err(|message| {
        Error::new(ErrorKind::Mapping, "invalid-template", message)
            .at(mapping.origin(map))
    })? {
        pieces.push(match piece {
            Piece::Attribute(query) => Piece::Attribute(resolve(&query)?),
            text => text,
        });
    }
    Ok(pieces)
}

/// The one name of a field, which is alphanumeric (RML-LV).
fn field_name(
    mapping: &Mapping,
    field: NamedOrBlankNodeRef<'_>,
) -> Result<String, Error> {
    let error = |code, message: String| {
        Error::new(ErrorKind::Mapping, code, message).at(mapping.origin(field))
    };
    let name = text(mapping.only_one(field, vocab::FIELD_NAME)?)
        .ok_or_else(|| error("field", "a field has a field name".into()))?;
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(error(
            "field-name",
            format!("the field name {name} is not alphanumeric"),
        ));
    }
    Ok(name)
}

/// Whether the results of a query language's queries have nodes to query.
fn has_nodes(language: Option<NamedNodeRef<'_>>) -> bool {
    language.is_some_and(|language| {
        [
            vocab::JSON_PATH,
            vocab::XPATH,
            vocab::XPATH_REFERENCE_FORMULATION,
        ]
        .contains(&language)
    })
}

/// The fields of one view.
struct Fields<'m> {
    mapping: &'m Mapping,
    /// The base IRI of the triples map that reads the view.
    base_iri: Option<String>,
    /// The keys of the view this one is on.
    inner_keys: BTreeMap<String, String>,
    /// The origins of the fields being added, outermost first.
    fields: Vec<String>,
}

impl<'m> Fields<'m> {
    /// Adds the fields of `holder`, a view or a field, in the order of their
    /// names, since the normal form has no order; `prefix` is the path of
    /// `holder` with a dot, empty for the view.
    fn add(
        &mut self,
        view: &mut View,
        holder: NamedOrBlankNodeRef<'m>,
        prefix: &str,
        parent: &Parent<'m>,
    ) -> Result<(), Error> {
        let mapping = self.mapping;
        let error = |node, code, message: String| {
            Error::new(ErrorKind::Mapping, code, message)
                .at(mapping.origin(node))
        };
        let mut fields = Vec::new();
        for field in mapping.objects(holder, vocab::FIELD) {
            let field = as_node(field).ok_or_else(|| {
                error(holder, "field", "a field is a node".into())
            })?;
            let name = field_name(mapping, field)?;
            if fields.iter().any(|(other, _)| *other == name) {
                return Err(error(
                    holder,
                    "field-name",
                    format!("two fields of one parent are named {name}"),
                ));
            }
            fields.push((name, field));
        }
        fields.sort_by(|(a, _), (b, _)| a.cmp(b));
        for (name, field) in fields {
            let origin = mapping.origin(field);
            if self.fields.contains(&origin) {
                return Err(error(
                    field,
                    "field-cycle",
                    "a field holds itself, through the fields it holds".into(),
                ));
            }
            self.fields.push(origin);
            self.field(view, field, &format!("{prefix}{name}"), parent)?;
            self.fields.pop();
        }
        Ok(())
    }

    /// Adds a field with path `path`: an Iterate on its parent's result, or
    /// for a computed field (a template, a constant or a function execution)
    /// an Extend and an Iterate on its values, so that each value is a row;
    /// then its fields.
    fn field(
        &mut self,
        view: &mut View,
        field: NamedOrBlankNodeRef<'m>,
        path: &str,
        parent: &Parent<'m>,
    ) -> Result<(), Error> {
        let mapping = self.mapping;
        let origin = mapping.origin(field);
        let error = |kind, message: String| {
            Error::new(kind, "field", message).at(origin.clone())
        };
        mapping
            .only_known_properties(
                field,
                &[
                    vocab::FIELD_NAME,
                    vocab::FIELD,
                    vocab::REFERENCE,
                    vocab::TEMPLATE,
                    vocab::CONSTANT,
                    vocab::FUNCTION_EXECUTION,
                    vocab::RETURN_MAP,
                    vocab::ITERATOR,
                    vocab::REFERENCE_FORMULATION,
                    vocab::CONDITION,
                ],
            )
            .map_err(|message| error(ErrorKind::Unsupported, message))?;
        let attribute = format!("v{}:{path}", view.depth);
        let ordinal = format!("{attribute}.#");
        let reference = string(mapping.object(field, vocab::REFERENCE));
        let template = string(mapping.object(field, vocab::TEMPLATE));
        let constant = mapping.object(field, vocab::CONSTANT);
        let execution = mapping.object(field, vocab::FUNCTION_EXECUTION);
        let given = [
            reference.is_some(),
            template.is_some(),
            constant.is_some(),
            execution.is_some(),
        ]
        .into_iter()
        .filter(|given| *given)
        .count();
        if given > 1 {
            return Err(error(
                ErrorKind::Mapping,
                "an expression field has one reference, template, constant \
                 or function execution"
                    .into(),
            ));
        }
        if execution.is_none()
            && mapping.object(field, vocab::RETURN_MAP).is_some()
        {
            return Err(error(
                ErrorKind::Mapping,
                "only a function-valued field has a return map".into(),
            ));
        }
        let expression_field = given == 1;
        let formulation =
            match mapping.only_one(field, vocab::REFERENCE_FORMULATION)? {
                Some(TermRef::NamedNode(formulation)) => Some(formulation),
                Some(_) => {
                    return Err(error(
                        ErrorKind::Unsupported,
                        "a reference formulation with a description is not \
                         translated yet"
                            .into(),
                    ))
                }
                None => None,
            };
        let iterator = string(mapping.only_one(field, vocab::ITERATOR)?);
        if expression_field && (formulation.is_some() || iterator.is_some()) {
            return Err(error(
                ErrorKind::Mapping,
                "an expression field has no iterator or reference formulation"
                    .into(),
            ));
        }
        // The parent of an expression field is the logical source or an
        // iterable field; an iterable field under an expression field reads
        // another format, which it declares, and any other one reads its
        // parent's (RML-LV).
        let (under_expression, parent_language) = match parent {
            Parent::Node {
                expression,
                language,
                ..
            } => (*expression, *language),
            Parent::Rows => (false, None),
        };
        if expression_field && under_expression {
            return Err(error(
                ErrorKind::Mapping,
                "an expression field is under the logical source or an \
                 iterable field"
                    .into(),
            ));
        }
        if !expression_field && under_expression && formulation.is_none() {
            return Err(error(
                ErrorKind::Mapping,
                "an iterable field under an expression field declares a \
                 reference formulation"
                    .into(),
            ));
        }
        if !expression_field
            && !under_expression
            && formulation.is_some_and(|f| Some(f) != parent_language)
        {
            return Err(error(
                ErrorKind::Mapping,
                "only an iterable field under an expression field declares \
                 another reference formulation than its parent's"
                    .into(),
            ));
        }
        // A condition makes a reference field computed, as a template field.
        let conditioned = !mapping.objects(field, vocab::CONDITION).is_empty();
        // The queries of a function execution's inputs and of the
        // conditions, which read the parent's value as a template's queries
        // do.
        let input_queries: Vec<String> = if execution.is_some() || conditioned {
            let mut context = self.function_context(view, field)?;
            if let Some(execution) = execution {
                function(mapping, field, execution, &mut context)?;
            }
            conditions(mapping, field, &mut context)?;
            context.queries.into_keys().collect()
        } else {
            Vec::new()
        };
        // A query reads a node, which a CSV field or a computed value lacks;
        // a field that declares a reference formulation parses such a value.
        let queries_nodes = reference.is_some()
            || template.is_some()
            || !input_queries.is_empty()
            || (!expression_field && !under_expression);
        if let Parent::Node { nodes: false, .. } = parent {
            if queries_nodes {
                return Err(error(
                    ErrorKind::Mapping,
                    format!(
                        "the field {path} queries a value without node; a \
                         field reads another format with its own reference \
                         formulation"
                    ),
                ));
            }
        }
        let mut iterate = IterateOp {
            ordinal: ordinal.clone(),
            outer: true,
            bound: Some(attribute.clone()),
            ..IterateOp::default()
        };
        // The query language of the field's results, whether they have nodes,
        // and whether the field gives at most one value per parent value.
        let (language, nodes, single) = if let (Some(reference), false) =
            (&reference, conditioned)
        {
            match parent {
                Parent::Node {
                    attribute: input,
                    language,
                    ..
                } => {
                    iterate.input = input.clone();
                    iterate.query_language =
                        language.map(|language| language.as_str().into());
                    let single = language.is_some_and(|language| {
                        single_valued(language, reference)
                    });
                    iterate.iterator = Some(reference.clone());
                    (*language, has_nodes(*language), single)
                }
                Parent::Rows => {
                    iterate.input = self.inner_key(view, reference, &origin)?;
                    (None, false, true)
                }
            }
        } else if expression_field {
            let mut single = true;
            // A second translation finds each query resolved to its value.
            let mut context = self.function_context(view, field)?;
            for query in input_queries {
                let (attribute, one) =
                    self.value(view, &query, parent, &origin)?;
                single &= one;
                context.queries.insert(query, attribute);
            }
            let value = match (execution, constant, &reference, &template) {
                (Some(execution), ..) => {
                    function(mapping, field, execution, &mut context)?
                }
                // a constant keeps its term, as in any expression map
                (_, Some(constant), ..) => Expression::Constant {
                    term: constant_term(constant, Role::Object).map_err(
                        |message| {
                            Error::new(
                                ErrorKind::Mapping,
                                "invalid-constant",
                                message,
                            )
                            .at(origin.clone())
                        },
                    )?,
                },
                (_, _, Some(reference), _) => {
                    let (attribute, one) =
                        self.value(view, reference, parent, &origin)?;
                    single &= one;
                    Expression::Reference { attribute }
                }
                (_, _, _, Some(template)) => Expression::Template {
                    pieces: pieces(mapping, field, template, |query| {
                        let (attribute, one) =
                            self.value(view, query, parent, &origin)?;
                        single &= one;
                        Ok(attribute)
                    })?,
                    encoding: Encoding::None,
                },
                _ => unreachable!("an expression field has one expression"),
            };
            let expression =
                guard(conditions(mapping, field, &mut context)?, value);
            view.reads_base_iri |= context.reads_base_iri;
            if !context.targets.is_empty() {
                return Err(error(
                    ErrorKind::Unsupported,
                    "a logical target in a field's function input or \
                     condition is not translated"
                        .into(),
                ));
            }
            view.source.then.push(Then::Operator(
                Operator::Extend(ExtendOp {
                    pairs: vec![ExtendPair {
                        attribute: attribute.clone(),
                        expression,
                        origin: vec![],
                    }],
                }),
                vec![origin.clone()],
            ));
            iterate.input = attribute.clone();
            (None, false, single)
        } else {
            let Parent::Node {
                attribute: input,
                language,
                ..
            } = parent
            else {
                return Err(error(
                    ErrorKind::Unsupported,
                    "an iterable field of a view on a view is not translated \
                     yet"
                    .into(),
                ));
            };
            iterate.input = input.clone();
            // A value with a lexical form is parsed as a document of the
            // field's reference formulation (RMLLVTC0007a); a node is queried.
            iterate.parse = under_expression;
            let language = formulation.or(*language);
            iterate.query_language =
                language.map(|language| language.as_str().into());
            iterate.iterator = iterator;
            (language, iterate.parse || has_nodes(language), false)
        };
        view.one_row &= single;
        view.source.then.push(Then::Operator(
            Operator::Iterate(Box::new(iterate)),
            vec![origin],
        ));
        let binder = view.source.then.len() - 1;
        if expression_field {
            view.keys.insert(path.into(), attribute.clone());
        }
        view.keys.insert(format!("{path}.#"), ordinal.clone());
        view.index.push(ordinal);
        self.add(
            view,
            field,
            &format!("{path}."),
            &Parent::Node {
                attribute,
                binder: Some(binder),
                language,
                nodes,
                expression: expression_field,
            },
        )
    }

    /// The context of `field`'s function execution: its fresh blank nodes are
    /// fresh per row of the view so far, and its IRIs take the base IRI of
    /// the triples map that reads the view.
    fn function_context(
        &self,
        view: &View,
        field: NamedOrBlankNodeRef<'m>,
    ) -> Result<Context, Error> {
        let mut context = Context::new(self.mapping, field, "")?;
        context.base_iri = self.base_iri.clone();
        context.index = view.index.clone();
        Ok(context)
    }

    /// The attribute of the values of a template's query, a list field of
    /// the Iterate of its parent or a key of the view this one is on, and
    /// whether it has at most one value.
    fn value(
        &mut self,
        view: &mut View,
        query: &str,
        parent: &Parent<'m>,
        origin: &str,
    ) -> Result<(String, bool), Error> {
        let Parent::Node {
            attribute,
            binder,
            language,
            ..
        } = parent
        else {
            return Ok((self.inner_key(view, query, origin)?, true));
        };
        let field = format!("{attribute}[{query}]");
        let single =
            language.is_some_and(|language| single_valued(language, query));
        let iterate = view.iterate(*binder);
        if !iterate.fields.iter().any(|known| known.attribute == field) {
            iterate.fields.push(Field {
                attribute: field.clone(),
                reference: query.into(),
                single_valued: single,
            });
        }
        Ok((field, single))
    }

    /// The attribute of a key of the view this one is on.
    fn inner_key(
        &self,
        view: &mut View,
        key: &str,
        origin: &str,
    ) -> Result<String, Error> {
        let attribute = self.inner_keys.get(key).ok_or_else(|| {
            Error::new(
                ErrorKind::Mapping,
                "view-key",
                format!("the logical view it is on has no key {key}"),
            )
            .at(origin.into())
        })?;
        view.read(attribute);
        Ok(attribute.clone())
    }
}
