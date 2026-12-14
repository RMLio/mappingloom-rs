# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

### Added
- **Breaking:** the Java `Options` record has a fifth component, `documentIri`, in its canonical constructor. The option `document_iri` (Java `Options.withDocumentIri`) is the absolute IRI the mapping was read from: the canonical `rml-kgc` pipeline resolves the mapping's relative IRIs against it, as Turtle asks, and it never becomes the processor's base IRI (`normalize_kgc` and `translator_kgc::translate` take it as a third argument); `translator-bin file` and `folder` pass each file's own `file:` IRI, and the option applies to stdin; the legacy translators ignore it.
- `translator_kgc` translates function executions with constant function, parameter and return maps, each given once, into `Function` expressions, and each condition into an `If` expression, nested when a term map has several; the normalizer rule `function-shortcuts` expands `rml:function`, `rml:parameter`, `rml:inputValue` and `rml:return` (see HANDBOOK: The canonical pipeline).
- `translator_kgc` translates logical targets on file paths, with their serialization, encoding and compression: each branch writes to the Targets of its term maps' logical targets, a join's triple to the child's, or else to the default Target; equal logical targets share one Target, and two different ones on the same file are a mapping error, where a path is compared without `.` segments, empty segments and the `..` that cancel a segment, and an absolute path under any root. A plan's Target other than the default has `access`, `serialization`, `encoding` and `compression` (see HANDBOOK: The canonical pipeline).
- `translator_kgc` translates every source of RML-IO and rml-io-registry except MQTT: file paths with encoding, compression and null values, XPath namespaces, CSVW tables with their dialect, D2RQ databases with SQL tables and queries, SPARQL endpoints and SPARQL queries on RDF files, DCAT distributions, and WoT Things over HTTP, Kafka and WebSocket; joins of Kafka or WebSocket sources are *unsupported*. A plan's Source has `Url`, `Database`, `SparqlEndpoint`, `Kafka` and `WebSocket` access, and `namespaces`, `encoding`, `compression` and `dialect` (see HANDBOOK: The canonical pipeline).
- `translator_kgc` translates gather maps (RML-CC) into `Gather` expressions: lists and containers, the append and cartesian-product strategies, empty collections, named and unnamed heads, and members that are term maps, gather maps or referencing object maps, which join another source with a `Nest` Join. A triples map without predicate-object maps whose subject map is a gather map writes its collections, in the graphs of the subject map's graph maps, without a triple: its Serializer has collection patterns (`collections`), and the normalizer rule `subject-graph-maps` keeps the graph maps of its subject map. A gather map in another position than subject, predicate or object map, and a join with a parent whose subject map is a gather map are *unsupported*. The normalizer gives gather maps and their members their term types, and `same-source-joins` inlines a referencing member over the same source (see HANDBOOK: The canonical pipeline).

### Changed
- **Breaking:** an `rml-kgc` mapping on the canonical pipeline without the `base_iri` option takes the processor's base IRI `http://example.org/`, as RML-Core requires; the document's `@base` only resolves the mapping's own relative IRIs, as in BURP. The legacy translators still take `@base`.
- **Breaking:** `translator_kgc` reports mappings it accepted as *mapping* errors: a property that RML allows once given twice (`repeated-property`), a literal `rml:baseIRI` (`base-iri`) or `rml:class` (`class`), an `rml:iterator` on a CSV source, a logical target on a function map or return map, a gather map as graph map (`invalid-term-type`, was *unsupported*), and logical views without fields, with a field name that is not alphanumeric, an expression field under an expression field, an iterable field under an expression field without reference formulation or elsewhere with another one than its parent's, and a view join without fields or with a field that is no leaf with one expression.
- **Breaking:** a gather map's head takes the default term type of its position, as any term map: in an object map a reference or function-valued head is a Literal, a *mapping* error, unless it has `rml:termType rml:IRI`.
- `translator_kgc` translates conditions on view fields and constant-valued view fields with their term (a typed literal, an IRI or a language-tagged literal), and ignores structural annotations; a parent subject map that `same-source-joins` inlines takes its parent's base IRI also in its function inputs and conditions.
- **Breaking:** a plan's `Join` compares its keys as SPARQL's `=` does, on their natural datatypes: numbers by value across their datatypes, booleans by value, other values as terms, so a number never equals a string (`JoinOp`, the plan schema).
- **Breaking:** `translator_kgc` makes a referencing object map without join condition over a logical source that is not effectively equal to its parent's a mapping error (`join-condition`), as RML-Core's `joinconditions.md` asks, and so a view join without join condition (`view`); both were the cartesian product. Two logical sources are effectively equal when they differ only in annotations (`rdfs:label`, …) or in a stated default (`rml:encoding rml:UTF-8`, …), as the spec's effective properties ask.
- `translator_kgc` gives an object map's constant string its language or datatype map (RMLTC0032a, RMLTC0032d).
- `translator_kgc` makes a triples map without logical source whose term maps have a reference or a template, also one without references, a mapping error (`expression-without-logical-source`, RMLTC0032b); constants, blank nodes without expression and function executions of those need no logical source.
- `translator_kgc` keys a fresh blank node by the origins of its triples map and of its term map, so two triples maps that share a blank node term map without expression have their own blank nodes, as they have their own unnamed gather heads (RMLTC0012g-JSON).
- **Breaking:** an `rml-kgc` mapping takes the canonical pipeline unless the request names `"translator": "legacy"`. The legacy translators, `translator_new_rml` and those of RML.io and ShExML, are at risk: a minor release removes them once each language has a canonical pipeline, and each plan they make carries the warning `at-risk`.
- **Breaking:** a plan reads a logical source with two operators, a `Read` of the data source's documents (access, encoding, compression, dialect, null values) and an `Iterate` of their records (`input`, query language, iterator, namespaces, `ordinal`, fields), in place of the `Source`; the parent side of a join renames `document` as it does `#`.
- `translator_kgc` translates logical views: each field is an Iterate on its parent's result, with an Extend for a template, constant or function-valued field, whose function inputs with an IRI term type take the base IRI of the triples map that reads the view (two such readers with different base IRIs are a mapping error), and a `Number` for the `#` of a view on a view that a reference reads, if the inner view gives several rows per record; a field that queries a value without node, unless it declares a reference formulation, a reference outside the view's keys, a cycle of views or fields, and two fields of one parent with one name are *mapping* errors, also in a view that no triples map reads. A view join is a Join with the parent view's rows that ranks each row's matches, which gives the index of the join's fields; a join's field that meets another field and a cycle through joins are *mapping* errors, and a view join of a stream is *unsupported*.
- The plan's `Iterate` can parse its input values (`parse`), keep a tuple without results (`outer`) and bind each result with its node (`bound`); the `Number` operator binds the position of each tuple in the order of its iteration index; a `Join` can be `LeftOuter`, and bind the rank of each match among a Left tuple's matches (`ordinal`, ordered by `order`), or be a `Nest`, which binds an attribute to the list of a Right attribute's values over the matches (`nest`, ordered by `order`); an `Extend` can bind `Gather` values, the collections and containers of RML-CC.
- `translator_kgc`'s plan snapshot tests cover the rml-io, rml-io-registry, rml-lv and rml-cc cases (`tests/io/`, `tests/lv/`, `tests/cc/`), and `tests/views.rs` the `#` of views on views.
- Maven Central deployments are named after the artifact and its version, such as `MappingLoom 0.10.1`.
- Every crate, the Node package and the Java jar declare the MIT license, and `LICENSE` names its holder, RDF Mapping Language (RML); the crates name Sitt Min Oo and Ben De Meester as authors.
- Shell scripts keep LF line endings (`.gitattributes`).
- HANDBOOK: the agent request contract follows the software-handbook contract of 2026-11-30.

## [0.10.0] - 2026-11-18

### Added
- `RELEASE.md` documents deploying the Java binding to Maven Central by hand.
- `translator_kgc` translates referencing object maps into an inner Join of the child's and the parent's Source on the child and parent maps of their join conditions, which compares lexical forms; without join conditions over another logical source, the Join gives the cartesian product (see HANDBOOK: The canonical pipeline). Plans have a Join operator, and Left and Right roles for its input edges.

### Changed
- **Breaking:** plan documents carry the algemaploom-rs version as `version` and no `producer`; a quad position is `{"attribute": …}` or `{"term": …}`, a constant term `{"iri": …}` or `{"literal": …}`, term type URI has its own `Uri` expression, and operator types have no `Op` suffix.
- HANDBOOK states the plans' value semantics where RML-KGC needs more than Min & Hartig; the comments and HANDBOOK paragraphs rewritten here break lines at clauses.

### Fixed
- `translator_kgc` reports every term map property it doesn't read as *unsupported*, such as RML-FNML's `rml:condition`, and checks the subject map of a triples map without predicate-object maps, and the subject map's graph maps, so that their errors are reported too.
- `translator_kgc`'s plan snapshots (`tests/core/`) are under version control.

## [0.9.0] - 2026-11-04

### Added
- Release tooling: `RELEASE.md` documents the steps; `bump-version.sh` checks the version format.
- Manual `conformance` CI job: MappingWeaver, built with this translator, runs the kg-construct test suites; a regression against MappingWeaver's expected results fails it (see HANDBOOK: Conformance).
- `algemaploom-plan` crate: the plans of the canonical pipeline, independent of any mapping language, serialized with a schema version and producer, and their JSON Schema in `schema/plan.schema.json`, which the Java jar also ships (see HANDBOOK: The canonical pipeline).
- `normalizer`: the RML-KGC core rule set, `normalize_kgc`, with links from the normal form to the original document (`nf:origin`), which name its blank nodes by skolem IRIs from their canonical labels.
- `pipeline-test` crate: test harness of the canonical pipeline, with graph cases for normalizer rules and plan snapshots validated against the plan schema.
- Translation requests and results (see HANDBOOK: Requests, results and errors): the caller names the language (`rml-kgc`, `rml-io` or `shexml`; `r2rml` has no translator yet) and may set the processor's base IRI and optimizer toggles; a translation gives a plan with warnings, or error records with a kind, a code and, for Turtle syntax errors, a location, also for a panic. `translator-bin` takes `--language`, `--base-iri`, `--optimizer`, `--options` and `--report`, and exits with 1 when the mapping can't be translated, 2 for usage and request errors, 3 for internal ones.
- `optimizer` crate: the optimizer framework of the canonical pipeline, with a `Rule` trait and per-rule toggles; it has no rules yet.
- `translator_kgc` crate: the canonical RML-KGC translator, which normalizes a mapping and translates its triples maps into an `algemaploom-plan` plan, with templates, constants, references, term types, datatype and language maps, fresh blank nodes, graphs and file sources (see HANDBOOK: The canonical pipeline). The request option `"translator": "canonical"` (`translator-bin --translator canonical`, Java `Options.withTranslator`) selects it; joins, function executions, gather maps, star maps, logical targets, logical views and other sources are *unsupported* errors for now.
- The Java jar carries the native libraries for macOS (x86_64 and aarch64), cross-compiled with cargo-zigbuild.

### Changed
- **Breaking:** the Java binding's `ITranslator.translate(mapping, Options)` returns a `Translation` (`plan()`, `warnings()`) and throws a `TranslationException` with the error records, through the native method `translateJson`; its `Cli` takes the language as its first argument.
- **Breaking:** the Python binding's `translate(mapping, options)` returns a `Translation` (`.plan`, `.warnings`) and raises `TranslationError` (`.errors`, `.warnings`); the Node.js binding's `translate(mapping, options)` returns `{plan, warnings}` and throws an `Error` named `TranslationError`.
- `translator-bin` is in its own crate, `translator-cli`, so the bindings' libraries leave out the CLI's dependencies; `normalizer` uses the logger in its example only.
- `translator-bin folder` translates the `.ttl` files, or the `.shexml` files for ShExML.
- `translator_new_rml::extractors::io::parse_str` takes the processor's base IRI.
- The dev profile builds the dependencies and `translator` with `opt-level = 1`, so the bindings' debug library links on Windows (GNU).
- CI: the jobs that build the Java binding share the native toolchains (`.native-targets`, `.apple-targets` for the jobs whose jar ships), and `build_native.sh` stops at the first failure; `bump-version.sh` updates `Cargo.lock` with `cargo update --workspace`.
- Java lib: don't build fat jar.
- Between releases the crates, the Java binding and the Node.js package carry the next patch `-SNAPSHOT` version; `bump-version.sh` sets it after each release.
- `translator_new_rml`'s tests against stored plans are plan snapshots (`plan_snapshots`, was `regression_tests`): they detect a change in a plan, and the conformance job checks whether a plan is right.
- `sparql-sat-checker` is marked unmaintained, and its crate documentation lists its known defects.
- `translator_new_rml`: an operator translator that looks up other mapping parts implements `StoreOperatorTranslator::translate_with_store` (extend, join, serializer); `OperatorTranslator::translate` is required for the others (see HANDBOOK: How a mapping becomes a plan)

### Fixed
- The Python module is `ltranslator`, the name that `build_python.sh` installs it under.
- `translator-bin stdin` and the Java binding's `Cli` read the mapping with its line breaks, so a Turtle comment ends at its line.
- `translator_new_rml`: the serializer assigns graphs per predicate-object map (the subject map's graphs plus its own, the default graph when there are none), so a graph map of one predicate-object map no longer moves the triples of the others.
- `translator_new_rml`: a predicate-object map with several `rml:objectMap` or `rml:object` values keeps all of them in the plan.

### Removed
- `translator`: `api::process_one_file`, `api::process_one_str`, `TranslatorHandler`, the `error` and `util` modules, and the guess of the RML translator from the R2RML namespace; `translator-bin -o/--outputFolderSuffix`, which had no effect.
- `SearchStore` fields and methods that nothing used: `reference_attr_map`, `add_reference_name`, `abs_ls_search_map`, `pm_search_map`, `om_search_map` and `gm_search_map`
- Commented-out `FileTranslatorHandler` implementation in `translator::rml`
- `normalizer.py`, a Python copy of the RML.io rule set
- `architecture/README.md`, a future-work note on the crate split, and the unused `websocket_example.ttl`

## [0.8.0] - 2026-08-19

### Added
- A CSV on the Web table (`csvw:Table`) is understood as a source. The table says where the data is (`csvw:url`) and which values stand for no value (`csvw:null`); the dialect it points at says how the rows are written, and the delimiter, quote character, encoding, header, trimming and the rest travel to the plan as the source's parse configuration. A table is read as a file, the way the RML v1 translator already reads one, so what is particular to it is the dialect and not where the data comes from. The nine CSVW test cases of the RML-IO registry are added as regression tests.
- `csvw:quoteChar` and `csvw:null` in the vocabulary. It held `csvw:quoteChars`, which CSVW does not define, so a dialect naming a quote character was passed over.

### Changed
- Translator API: remove `FileTranslatorHandler` and `StringTranslatorHandler` traits, this is now one `TranslatorHandler` trait.
- Added `-p` parameter to pretty-print the generated mapping plan in the CLI translator app.

### Fixed
- `rml:SQL2008Table` and `rml:SQL2008Query` are recognised as reference formulations. RML-IO gives a relational source's reference formulation those names, but only the earlier `rml:SQLTable` and `rml:SQLQuery` were known, so a mapping reading from a database was rejected with "Unsupported reference formulation". Of the RML-IO registry test cases that MappingLoom could not translate, 77 translate now; test case RMLSTC0006a is no longer ignored.
- Test case RMLLVTC0010d, a logical view join on a template-valued field, is no longer ignored: it translates, and the reason it carried no longer holds.
- Base IRI was missing in [RMLTC0002a-CSV.ttl](crates/translator_rml/resources/csv-testcases/RMLTC0002a-CSV.ttl).

## [0.7.1] - 2026-07-16

### Fixed
- Source operator: inner fields of an expression field are also added now.
- bump-version: run `cargo check` after updating `Cargo.toml` to ensure `Cargo.lock` is also updated.

## [0.7.0] - 2026-07-16

### Changed
- The `reference` and `constant` properties in a source's Field is replaced by a single `expression` property, whose value is a function similar to the function in the Extend operator.
- Removed unused crate `weaver`

### Added
- CI: check if CHANGELOG.md is updated when committing to a new branch.

## [0.6.9] - 2026-07-15

### Added
- Regression tests for the RML-IO, RML-CC, RML-FNML and RML-STAR specifications.

### Fixed
- Base IRI extraction from an `@base` statement: the line is now trimmed before parsing, so the base IRI is extracted correctly on CRLF line endings (previously a trailing `" ."` could leak into it).

## [0.6.8] - 2026-07-07

### Fixed
- `bump-version.sh` script to include `Cargo.lock`

## [0.6.7] - 2026-07-07

### Fixed
- RML: Self-joins are detected and removed when logical sources are "effectively equal".
- RML template parsing.
- RML: Don't require an expression map if the term type is `rml:BlankNode`.

### Changed
- Refactored crate `operator` to be more modular and easier to maintain.

## [0.6.6] - 2026-03-18

### Fixed
- `SerializerOperatorTranslator`: don't apply graph mapping in case of a join because that's already handled by the `JoinTranslator`. Fixes <https://gitlab.ilabt.imec.be/rml/proc/algemaploom-rs/-/issues/47>
- Use official rust Docker image in GitLab CI

[0.10.0]: https://github.com/RMLio/mappingloom-rs/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/RMLio/mappingloom-rs/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/RMLio/mappingloom-rs/compare/v0.7.1...v0.8.0
[0.7.1]: https://github.com/RMLio/mappingloom-rs/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/RMLio/mappingloom-rs/compare/v0.6.9...v0.7.0
[0.6.9]: https://github.com/RMLio/mappingloom-rs/compare/v0.6.8...v0.6.9
[0.6.8]: https://github.com/RMLio/mappingloom-rs/compare/v0.6.7...v0.6.8
[0.6.7]: https://github.com/RMLio/mappingloom-rs/compare/v0.6.6...v0.6.7
[0.6.6]: https://github.com/RMLio/mappingloom-rs/compare/v0.6.6...v0.6.5
