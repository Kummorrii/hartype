//! Compares two recordings and reports what changed.

use std::collections::{BTreeMap, BTreeSet};

use crate::endpoints::EndpointKey;
use crate::infer::{EndpointTypes, Field, Object, Type};
use crate::typescript::property_name;

type Endpoints = BTreeMap<EndpointKey, EndpointTypes>;

/// One endpoint that differs. It borrows its key from the recordings.
pub struct Difference<'a> {
    key: &'a EndpointKey,
    change: Change,
}

enum Change {
    Added,
    NotSeen,
    /// One line of text for each field that differs.
    Fields(Vec<String>),
}

/// Finds every endpoint that differs, in the same order `list` uses.
pub fn compare<'a>(old: &'a Endpoints, new: &'a Endpoints) -> Vec<Difference<'a>> {
    let keys: BTreeSet<&EndpointKey> = old.keys().chain(new.keys()).collect();

    let mut differences = Vec::new();
    for key in keys {
        let change = match (old.get(key), new.get(key)) {
            (Some(old), Some(new)) => {
                let fields = compare_endpoint(old, new);
                if fields.is_empty() {
                    continue;
                }
                Change::Fields(fields)
            }
            (Some(_), None) => Change::NotSeen,
            (None, _) => Change::Added,
        };
        differences.push(Difference { key, change });
    }
    differences
}

/// Writes the differences as text.
pub fn render(differences: &[Difference]) -> String {
    if differences.is_empty() {
        return "No differences found.\n".to_string();
    }

    let width = |text: fn(&EndpointKey) -> &str| {
        let lengths = differences.iter().map(|d| text(d.key).chars().count());
        lengths.max().unwrap_or_default()
    };
    let method_width = width(|key| &key.method);
    let host_width = width(|key| &key.host);

    let mut report = String::new();
    for Difference { key, change } in differences {
        let (symbol, note) = match change {
            Change::Added => ("+", "  (added in the new recording)"),
            Change::NotSeen => ("-", "  (not seen in the new recording)"),
            Change::Fields(_) => ("~", ""),
        };
        let EndpointKey { method, host, path } = key;
        report.push_str(&format!(
            "{symbol} {method:<method_width$}  {host:<host_width$}  {path}{note}\n"
        ));
        if let Change::Fields(fields) = change {
            for field in fields {
                report.push_str(&format!("    {field}\n"));
            }
        }
    }

    let summary = match differences.len() {
        1 => "1 endpoint differs.".to_string(),
        count => format!("{count} endpoints differ."),
    };
    report.push_str(&format!("\n{summary}\n"));
    report
}

fn compare_endpoint(old: &EndpointTypes, new: &EndpointTypes) -> Vec<String> {
    let mut changes = Vec::new();
    compare_fields(
        "request",
        request_field(old).as_ref(),
        request_field(new).as_ref(),
        &mut changes,
    );
    compare_types("response", &old.response, &new.response, &mut changes);
    changes
}

/// Treats the request body like a field, because it can be missing too.
fn request_field(types: &EndpointTypes) -> Option<Field> {
    (types.bodies > 0).then(|| Field {
        ty: types.json_body.clone().unwrap_or_default(),
        optional: types.bodies < types.calls,
    })
}

fn compare_fields(path: &str, old: Option<&Field>, new: Option<&Field>, changes: &mut Vec<String>) {
    match (old, new) {
        (Some(old), Some(new)) => compare_types(path, &old.ty, &new.ty, changes),
        // An optional field was already missing sometimes, so this is no news.
        (Some(old), None) if old.optional => {}
        (Some(old), None) => changes.push(format!("- {path}: {}", describe(&old.ty))),
        (None, Some(new)) => changes.push(format!("+ {path}: {}", describe(&new.ty))),
        (None, None) => {}
    }
}

/// Compares two types, then looks inside their lists and objects.
fn compare_types(path: &str, old: &Type, new: &Type, changes: &mut Vec<String>) {
    // An unknown type tells us nothing, so it can't count as a change.
    let unknown = Type::default();
    if *old == unknown || *new == unknown {
        return;
    }

    let (before, after) = (describe(old), describe(new));
    if before != after {
        changes.push(format!("~ {path}: {before} -> {after}"));
    }
    if let (Some(old), Some(new)) = (&old.array, &new.array) {
        compare_types(&format!("{path}[]"), old, new, changes);
    }
    if let (Some(old), Some(new)) = (&old.object, &new.object) {
        compare_objects(path, old, new, changes);
    }
}

fn compare_objects(path: &str, old: &Object, new: &Object, changes: &mut Vec<String>) {
    let (Object::Fields(old), Object::Fields(new)) = (old, new) else {
        // The keys are private data, so only the values can be compared.
        let (old, new) = (old.clone().into_value_type(), new.clone().into_value_type());
        return compare_types(&format!("{path}[key]"), &old, &new, changes);
    };

    let names: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    for name in names {
        let path = format!("{path}.{}", property_name(name));
        compare_fields(&path, old.get(name), new.get(name), changes);
    }
}

/// Names a type in a few words, such as `string | null`, without its contents.
fn describe(ty: &Type) -> String {
    let kinds: Vec<&str> = [
        (ty.object.is_some(), "object"),
        (ty.array.is_some(), "array"),
        (ty.string, "string"),
        (ty.number, "number"),
        (ty.boolean, "boolean"),
        (ty.null, "null"),
    ]
    .into_iter()
    .filter_map(|(seen, name)| seen.then_some(name))
    .collect();

    if kinds.is_empty() {
        "unknown".to_string()
    } else {
        kinds.join(" | ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// Merges the samples on each side, then compares the two sides.
    fn changes(old: &[Value], new: &[Value]) -> Vec<String> {
        let merged = |samples: &[Value]| {
            samples
                .iter()
                .map(Type::of)
                .fold(Type::default(), Type::merge)
        };
        let mut changes = Vec::new();
        compare_types("response", &merged(old), &merged(new), &mut changes);
        changes
    }

    #[test]
    fn finds_changes_inside_lists_and_objects() {
        assert_eq!(
            changes(
                &[json!({"a": {"b": [{"c": 1}]}})],
                &[json!({"a": {"b": [{"c": "x", "first-name": true}]}})]
            ),
            [
                "~ response.a.b[].c: number -> string",
                "+ response.a.b[].\"first-name\": boolean"
            ]
        );
    }

    #[test]
    fn shows_every_member_of_a_union() {
        assert_eq!(
            changes(&[json!({"a": 1})], &[json!({"a": []}), json!({"a": null})]),
            ["~ response.a: number -> array | null"]
        );
    }

    #[test]
    fn unknown_types_are_not_changes() {
        assert!(changes(&[json!([])], &[json!([1])]).is_empty());
        assert!(changes(&[], &[json!({"a": 1})]).is_empty());
    }

    #[test]
    fn a_field_that_was_optional_may_be_missing() {
        let old = [json!({"a": 1, "b": 1}), json!({"a": 1})];

        assert!(changes(&old, &[json!({"a": 1})]).is_empty());
        assert!(changes(&[json!({"a": 1, "b": 1})], &old).is_empty());
    }

    #[test]
    fn private_keys_are_compared_by_value_type_only() {
        assert!(changes(&[json!({"12": 1})], &[json!({"57": 1})]).is_empty());
        assert_eq!(
            changes(&[json!({"12": 1})], &[json!({"57": "x"})]),
            ["~ response[key]: number -> string"]
        );
    }

    #[test]
    fn a_new_request_body_is_reported() {
        let without = EndpointTypes {
            calls: 1,
            ..EndpointTypes::default()
        };
        let with = EndpointTypes {
            calls: 1,
            bodies: 1,
            json_body: Some(Type::of(&json!({"a": 1}))),
            ..EndpointTypes::default()
        };

        assert_eq!(compare_endpoint(&without, &with), ["+ request: object"]);
        assert_eq!(compare_endpoint(&with, &without), ["- request: object"]);
    }
}
