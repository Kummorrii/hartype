//! Works out types from JSON samples. Only names and types are kept here,
//! never the recorded values.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::endpoints::{self, EndpointKey};
use crate::har::Entry;

/// Every kind of value seen in one place. More than one means a union, such
/// as `string | null`. None at all means we don't know the type.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Type {
    pub null: bool,
    pub boolean: bool,
    pub number: bool,
    pub string: bool,
    pub array: Option<Box<Type>>,
    pub object: Option<Object>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Object {
    /// An object with known field names.
    Fields(BTreeMap<String, Field>),
    /// An object whose keys are data, such as user IDs. The keys are dropped.
    Map(Box<Type>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub ty: Type,
    pub optional: bool,
}

/// What the samples tell us about one endpoint.
#[derive(Debug, Default)]
pub struct EndpointTypes {
    pub calls: usize,
    /// True if any call used `https://`.
    pub https: bool,
    pub query: BTreeSet<String>,
    /// How many calls sent a request body.
    pub bodies: usize,
    /// The merged JSON body, or `None` if no body was JSON.
    pub json_body: Option<Type>,
    pub response: Type,
}

/// Groups the JSON requests by endpoint and merges their samples.
pub fn collect(entries: &[Entry]) -> BTreeMap<EndpointKey, EndpointTypes> {
    let mut found: BTreeMap<EndpointKey, EndpointTypes> = BTreeMap::new();

    for entry in entries {
        let Some(key) = endpoints::endpoint_key(entry) else {
            continue;
        };
        // `fetch` refuses to send a body with GET or HEAD.
        let can_have_body = !matches!(key.method.as_str(), "GET" | "HEAD");
        let types = found.entry(key).or_default();

        types.calls += 1;
        types.https |= entry.request.url.starts_with("https://");
        types
            .query
            .extend(endpoints::query_names(&entry.request.url));

        if let Some(body) = entry.request.post_data.as_ref().filter(|_| can_have_body) {
            types.bodies += 1;
            if endpoints::is_json(&body.mime_type) {
                let sample = body.json().as_ref().map(Type::of).unwrap_or_default();
                let known = types.json_body.take().unwrap_or_default();
                types.json_body = Some(known.merge(sample));
            }
        }

        // Error bodies look different, so only successes shape the type.
        if (200..300).contains(&entry.response.status)
            && let Some(value) = entry.response.content.json()
        {
            types.response = std::mem::take(&mut types.response).merge(Type::of(&value));
        }
    }

    found
}

impl Type {
    /// The type of a single JSON value.
    pub fn of(value: &Value) -> Type {
        let mut ty = Type::default();
        match value {
            Value::Null => ty.null = true,
            Value::Bool(_) => ty.boolean = true,
            Value::Number(_) => ty.number = true,
            Value::String(_) => ty.string = true,
            Value::Array(items) => {
                ty.array = Some(Box::new(merge_all(items.iter().map(Type::of))));
            }
            Value::Object(fields) => ty.object = Some(Object::of(fields)),
        }
        ty
    }

    /// Combines two types into one that accepts both.
    pub fn merge(self, other: Type) -> Type {
        Type {
            null: self.null || other.null,
            boolean: self.boolean || other.boolean,
            number: self.number || other.number,
            string: self.string || other.string,
            array: merge_options(self.array, other.array, |a, b| Box::new(a.merge(*b))),
            object: merge_options(self.object, other.object, Object::merge),
        }
    }
}

impl Object {
    fn of(fields: &serde_json::Map<String, Value>) -> Object {
        if fields.keys().any(|key| endpoints::is_private_name(key)) {
            return Object::Map(Box::new(merge_all(fields.values().map(Type::of))));
        }
        let fields = fields.iter().map(|(name, value)| {
            let field = Field {
                ty: Type::of(value),
                optional: false,
            };
            (name.clone(), field)
        });
        Object::Fields(fields.collect())
    }

    fn merge(self, other: Object) -> Object {
        match (self, other) {
            (Object::Fields(a), Object::Fields(b)) => Object::Fields(merge_fields(a, b)),
            // If either one is a map, the result has to be a map too.
            (a, b) => Object::Map(Box::new(a.into_value_type().merge(b.into_value_type()))),
        }
    }

    /// One type that covers every value in the object.
    pub fn into_value_type(self) -> Type {
        match self {
            Object::Fields(fields) => merge_all(fields.into_values().map(|field| field.ty)),
            Object::Map(ty) => *ty,
        }
    }
}

/// Keeps every field from both sides. A field only one side has is optional.
fn merge_fields(
    a: BTreeMap<String, Field>,
    mut b: BTreeMap<String, Field>,
) -> BTreeMap<String, Field> {
    let mut merged = BTreeMap::new();
    for (name, left) in a {
        let field = match b.remove(&name) {
            Some(right) => Field {
                ty: left.ty.merge(right.ty),
                optional: left.optional || right.optional,
            },
            None => Field {
                optional: true,
                ..left
            },
        };
        merged.insert(name, field);
    }
    // Whatever is left in `b` was missing from `a`.
    for (name, right) in b {
        merged.insert(
            name,
            Field {
                optional: true,
                ..right
            },
        );
    }
    merged
}

fn merge_all(types: impl Iterator<Item = Type>) -> Type {
    types.fold(Type::default(), Type::merge)
}

fn merge_options<T>(a: Option<T>, b: Option<T>, merge: impl Fn(T, T) -> T) -> Option<T> {
    match (a, b) {
        (Some(a), Some(b)) => Some(merge(a, b)),
        (a, b) => a.or(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn merged(samples: &[Value]) -> Type {
        merge_all(samples.iter().map(Type::of))
    }

    fn fields(ty: &Type) -> &BTreeMap<String, Field> {
        match &ty.object {
            Some(Object::Fields(fields)) => fields,
            other => panic!("expected named fields, got {other:?}"),
        }
    }

    #[test]
    fn a_field_missing_from_some_samples_is_optional() {
        let ty = merged(&[
            json!({"a": 1, "b": 1}),
            json!({"a": 2}),
            json!({"a": 3, "b": 3}),
        ]);

        assert!(!fields(&ty)["a"].optional);
        assert!(fields(&ty)["b"].optional);
    }

    #[test]
    fn different_types_become_a_union() {
        let ty = merged(&[json!({"a": 1}), json!({"a": "x"}), json!({"a": null})]);
        let a = &fields(&ty)["a"].ty;

        assert!(a.number && a.string && a.null);
        assert!(!a.boolean);
    }

    #[test]
    fn an_empty_array_learns_from_a_full_one() {
        assert_eq!(merged(&[json!([]), json!([1])]), Type::of(&json!([1])));
    }

    #[test]
    fn sample_order_does_not_matter() {
        let samples = [
            json!({"a": [], "b": {"12": true}}),
            json!({"a": [{"x": 1}], "b": {}}),
            json!({"b": {"name": "n"}, "c": null}),
        ];
        let mut backwards = samples.clone();
        backwards.reverse();

        assert_eq!(merged(&samples), merged(&backwards));
    }

    #[test]
    fn ids_and_emails_used_as_keys_are_not_kept() {
        for key in ["12", "3f2b8c1e-0000-4000-8000-1234567890ab", "a@b.test"] {
            let ty = Type::of(&json!({ key: true }));
            assert_eq!(
                ty.object,
                Some(Object::Map(Box::new(Type::of(&json!(true)))))
            );
        }
        // JSON-LD uses names like this, and they are not private.
        assert!(fields(&Type::of(&json!({"@type": "x"}))).contains_key("@type"));
    }
}
