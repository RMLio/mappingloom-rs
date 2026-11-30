//! Logical views (RML-LV): after the Read and the Iterate of the logical
//! source a view is on, one Iterate per field, which expands the record into
//! the view's rows.
//!
//! The attributes of a view are named after its depth `d`, the number of
//! views it is on: `v0:<it>` is the record of a view on a logical source,
//! `v{d}:{path}` a field's result and `v{d}:{path}.#` its index, so that the
//! fields of a view on a view never meet those of the view it is on.

use std::collections::BTreeMap;

use algemaploom_plan::{
    Encoding, Expression, ExtendOp, ExtendPair, Field, IterateOp, NumberOp,
    Operator, Piece, ProjectOp,
};
use oxigraph::model::{NamedNodeRef, NamedOrBlankNodeRef, TermRef};

use crate::mapping::{as_node, string, text, Mapping};
use crate::source::{logical_source, single_valued, Source};
use crate::term_map::parse_template;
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
    },
    Rows,
}

impl View {
    /// Translates the logical view `view` and the views it is on.
    pub fn new(
        mapping: &Mapping,
        view: NamedOrBlankNodeRef<'_>,
    ) -> Result<Self, Error> {
        Self::on(mapping, view, &mut Vec::new())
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
            self.source
                .then
                .push((Operator::Extend(ExtendOp { pairs }), origin.clone()));
        }
        let mut attributes: Vec<String> = queries.values().cloned().collect();
        attributes.extend(self.index.iter().cloned());
        self.source
            .then
            .push((Operator::Project(ProjectOp { attributes }), origin));
        self.source.renamed = self.index;
        Ok((self.source, vec![self.source_origin]))
    }

    fn on(
        mapping: &Mapping,
        view: NamedOrBlankNodeRef<'_>,
        views: &mut Vec<String>,
    ) -> Result<Self, Error> {
        let origin = mapping.origin(view);
        let error = |kind, message: &str| {
            Error::new(kind, "view", message.into()).at(origin.clone())
        };
        if views.contains(&origin) {
            return Err(error(
                ErrorKind::Mapping,
                "a logical view is on itself, through the views it is on",
            ));
        }
        views.push(origin.clone());
        mapping
            .only_known_properties(view, &[vocab::VIEW_ON, vocab::FIELD])
            .map_err(|message| error(ErrorKind::Unsupported, &message))?;
        let on = mapping.node(view, vocab::VIEW_ON).ok_or_else(|| {
            error(
                ErrorKind::Mapping,
                "a logical view is on a logical source or view",
            )
        })?;
        let (mut this, parent, inner_keys) =
            if mapping.object(on, vocab::VIEW_ON).is_some() {
                let mut inner = Self::on(mapping, on, views)?;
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
                };
                let parent = Parent::Node {
                    attribute: RECORD.into(),
                    binder: None,
                    language: Some(language),
                    nodes: true,
                };
                (this, parent, BTreeMap::new())
            };
        Fields {
            mapping,
            inner_keys,
            fields: Vec::new(),
        }
        .add(&mut this, view, "", &parent)?;
        Ok(this)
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
                (Operator::Number(number.op), vec![number.origin]),
            );
        }
        Ok(())
    }

    /// The Iterate at a position of the operators, or the one on the
    /// documents.
    fn iterate(&mut self, binder: Option<usize>) -> &mut IterateOp {
        match binder {
            None => &mut self.source.iterate,
            Some(at) => match &mut self.source.then[at].0 {
                Operator::Iterate(iterate) => iterate,
                _ => unreachable!("a binder is an Iterate"),
            },
        }
    }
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
            let name = text(mapping.object(field, vocab::FIELD_NAME))
                .ok_or_else(|| {
                    error(field, "field", "a field has a field name".into())
                })?;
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
    /// for a computed field (a template or a constant) an Extend and an
    /// Iterate on its values, so that each value is a row; then its fields.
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
                    vocab::ITERATOR,
                    vocab::REFERENCE_FORMULATION,
                ],
            )
            .map_err(|message| error(ErrorKind::Unsupported, message))?;
        let attribute = format!("v{}:{path}", view.depth);
        let ordinal = format!("{attribute}.#");
        let reference = string(mapping.object(field, vocab::REFERENCE));
        let template = string(mapping.object(field, vocab::TEMPLATE));
        let constant = mapping.object(field, vocab::CONSTANT);
        let given =
            [reference.is_some(), template.is_some(), constant.is_some()]
                .into_iter()
                .filter(|given| *given)
                .count();
        if given > 1 {
            return Err(error(
                ErrorKind::Mapping,
                "an expression field has one reference, template or constant"
                    .into(),
            ));
        }
        let expression_field = given == 1;
        let formulation =
            match mapping.object(field, vocab::REFERENCE_FORMULATION) {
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
        let iterator = string(mapping.object(field, vocab::ITERATOR));
        if expression_field && (formulation.is_some() || iterator.is_some()) {
            return Err(error(
                ErrorKind::Mapping,
                "an expression field has no iterator or reference formulation"
                    .into(),
            ));
        }
        // A query reads a node, which a CSV field or a computed value lacks;
        // a field that declares a reference formulation parses such a value.
        let queries_nodes = reference.is_some()
            || template.is_some()
            || (!expression_field && formulation.is_none());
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
        let (language, nodes, single) = if let Some(reference) = reference {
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
                        single_valued(language, &reference)
                    });
                    iterate.iterator = Some(reference);
                    (*language, has_nodes(*language), single)
                }
                Parent::Rows => {
                    iterate.input =
                        self.inner_key(view, &reference, &origin)?;
                    (None, false, true)
                }
            }
        } else if expression_field {
            let mut single = true;
            let pieces = match (template, constant) {
                (Some(template), _) => {
                    let mut pieces = Vec::new();
                    for piece in parse_template(&template)
                        .map_err(|message| error(ErrorKind::Mapping, message))?
                    {
                        pieces.push(match piece {
                            Piece::Attribute(query) => {
                                let (attribute, one) =
                                    self.value(view, &query, parent, &origin)?;
                                single &= one;
                                Piece::Attribute(attribute)
                            }
                            text => text,
                        });
                    }
                    pieces
                }
                (None, Some(TermRef::Literal(literal)))
                    if literal.language().is_none() =>
                {
                    vec![Piece::Text(literal.value().into())]
                }
                _ => {
                    return Err(error(
                        ErrorKind::Unsupported,
                        "a constant-valued field other than a string is not \
                         translated yet"
                            .into(),
                    ))
                }
            };
            view.source.then.push((
                Operator::Extend(ExtendOp {
                    pairs: vec![ExtendPair {
                        attribute: attribute.clone(),
                        expression: Expression::Template {
                            pieces,
                            encoding: Encoding::None,
                        },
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
            iterate.parse = formulation.is_some();
            let language = formulation.or(*language);
            iterate.query_language =
                language.map(|language| language.as_str().into());
            iterate.iterator = iterator;
            (language, iterate.parse || has_nodes(language), false)
        };
        view.one_row &= single;
        view.source
            .then
            .push((Operator::Iterate(Box::new(iterate)), vec![origin]));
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
            },
        )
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
