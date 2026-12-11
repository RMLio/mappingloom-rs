//! The canonical translator on the kg-construct cases of each module it
//! translates, which `translator_new_rml` keeps under its `resources/test/`.
//! Each case has a snapshot in `tests/<module>/<case>.json`: the plan,
//! validated against the plan schema, or the translation errors. Whether a
//! plan is right is decided by running it (HANDBOOK: Conformance).

use std::fs;
use std::path::Path;

use pipeline_test::{assert_json_snapshot, assert_plan_snapshot};
use serde_json::{json, Value};

const BASE: Option<&str> = Some("http://example.com/base/");

#[test]
fn core_cases() {
    module_cases("rml-core-tests", "core");
}

/// rml-io and rml-io-registry.
#[test]
fn io_cases() {
    module_cases("rml-io-tests", "io");
}

#[test]
fn fnml_cases() {
    module_cases("rml-fnml-tests", "fnml");
}

#[test]
fn cc_cases() {
    module_cases("rml-cc-tests", "cc");
}

#[test]
fn lv_cases() {
    module_cases("rml-lv-tests", "lv");
}

fn module_cases(cases: &str, module: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let cases = root
        .join("../translator_new_rml/resources/test")
        .join(cases);
    let mut cases: Vec<_> = fs::read_dir(cases)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    cases.sort();
    for case in cases {
        let name = case.file_name().unwrap().to_string_lossy().to_string();
        // LF line endings, also in a Windows checkout,
        // so that a multi-line literal gives the same snapshot everywhere
        let mapping = fs::read_to_string(case.join("mapping.ttl"))
            .unwrap()
            .replace("\r\n", "\n");
        let snapshot =
            root.join("tests").join(module).join(format!("{name}.json"));
        match translator_kgc::translate(&mapping, BASE, None) {
            Ok(plan) => assert_plan_snapshot(&plan.document(), &snapshot),
            Err(errors) => {
                let errors: Value = errors
                    .iter()
                    .map(|error| {
                        json!({
                            "kind": format!("{:?}", error.kind),
                            "code": error.code,
                            "message": error.message,
                        })
                    })
                    .collect();
                assert_json_snapshot(&json!({ "errors": errors }), &snapshot);
            }
        }
    }
}
