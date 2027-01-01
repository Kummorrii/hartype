//! Writes the TypeScript client.
//!
//! Recorded names can contain any character, so they only enter the file
//! through `quote`, `property_name`, `comment` or `words`.

use std::collections::{BTreeMap, BTreeSet};

use crate::endpoints::EndpointKey;
use crate::infer::{EndpointTypes, Object, Type};

/// The part of the file that is the same for every recording.
const RUNTIME: &str = include_str!("runtime.ts");

/// Builds the whole `.ts` file as text.
pub fn render(endpoints: &BTreeMap<EndpointKey, EndpointTypes>) -> String {
    let mut hosts: BTreeMap<&str, Vec<(&EndpointKey, &EndpointTypes)>> = BTreeMap::new();
    for (key, types) in endpoints {
        hosts.entry(&key.host).or_default().push((key, types));
    }

    // Git on Windows may check `runtime.ts` out with `\r\n` line endings.
    let mut file = RUNTIME.replace("\r\n", "\n");
    let mut client_names = BTreeSet::new();
    let mut type_names = BTreeSet::new();
    for (host, endpoints) in hosts {
        let client_name = unique(format!("create{}Client", words(host)), &mut client_names);
        file.push_str(&render_host(
            host,
            &client_name,
            &endpoints,
            &mut type_names,
        ));
    }
    file
}

/// Writes the types and the client function for one host.
fn render_host(
    host: &str,
    client_name: &str,
    endpoints: &[(&EndpointKey, &EndpointTypes)],
    type_names: &mut BTreeSet<String>,
) -> String {
    let mut types_text = String::new();
    let mut methods = String::new();
    let mut function_names = BTreeSet::new();

    for (key, types) in endpoints {
        let function = unique(function_name(&key.method, &key.path), &mut function_names);
        // Two hosts can share a function name, but type names are file-wide.
        let type_name = unique(capitalize(&function), type_names);

        let response = render_type(&types.response, 0);
        types_text.push_str(&format!(
            "\nexport type {type_name}Response = {response};\n"
        ));
        if let Some(body) = &types.json_body {
            let body = render_type(body, 0);
            types_text.push_str(&format!("\nexport type {type_name}Body = {body};\n"));
        }
        methods.push_str(&render_method(key, types, &function, &type_name));
    }

    let scheme = if endpoints.iter().any(|(_, types)| types.https) {
        "https"
    } else {
        "http"
    };
    let base_url = quote(&format!("{scheme}://{host}"));
    let host = comment(host);
    format!(
        "{types_text}
/** Client for {host}. Only give it headers meant for this host. */
export function {client_name}(options: ClientOptions = {{}}) {{
  const baseUrl = {base_url};
  return {{
{methods}  }};
}}
"
    )
}

/// Writes one function of a client, such as `getUsersById`.
fn render_method(
    key: &EndpointKey,
    types: &EndpointTypes,
    function: &str,
    type_name: &str,
) -> String {
    // What the caller passes in, and what we hand on to `send`.
    let mut args: Vec<String> = id_names(&key.path)
        .iter()
        .map(|name| format!("{name}: string | number"))
        .collect();
    let mut parts = Vec::new();
    let mut required = !args.is_empty();

    if !types.query.is_empty() {
        let names: Vec<String> = types
            .query
            .iter()
            .map(|name| format!("{}?: QueryValue", property_name(name)))
            .collect();
        args.push(format!("query?: {{ {} }}", names.join("; ")));
        parts.push("query: args.query");
    }
    if types.bodies > 0 {
        let optional = types.bodies < types.calls;
        required |= !optional;
        let mark = if optional { "?" } else { "" };
        if types.json_body.is_some() {
            args.push(format!("body{mark}: {type_name}Body"));
            parts.push("json: args.body");
        } else {
            args.push(format!("body{mark}: BodyInit"));
            parts.push("raw: args.body");
        }
    }

    let args = if args.is_empty() {
        String::new()
    } else {
        let default = if required { "" } else { " = {}" };
        format!("args: {{ {} }}{default}", args.join("; "))
    };
    let parts = if parts.is_empty() {
        String::new()
    } else {
        format!(", {{ {} }}", parts.join(", "))
    };

    format!(
        "    /** {} {} */
    {function}: ({args}): Promise<{type_name}Response> =>
      send(options, baseUrl, {}, {}{parts}),
",
        comment(&key.method),
        comment(&key.path),
        quote(&key.method),
        path_expression(&key.path),
    )
}

/// Writes a type. `depth` is how far the surrounding code is indented.
fn render_type(ty: &Type, depth: usize) -> String {
    union_members(ty, depth).join(" | ")
}

/// Writes each kind of value on its own, in a fixed order.
fn union_members(ty: &Type, depth: usize) -> Vec<String> {
    let mut union = Vec::new();
    if let Some(object) = &ty.object {
        union.push(render_object(object, depth));
    }
    if let Some(items) = &ty.array {
        let members = union_members(items, depth);
        let items = members.join(" | ");
        // Without brackets, `a | b[]` would mean "a, or a list of b".
        union.push(if members.len() > 1 {
            format!("({items})[]")
        } else {
            format!("{items}[]")
        });
    }
    for (seen, name) in [
        (ty.string, "string"),
        (ty.number, "number"),
        (ty.boolean, "boolean"),
        (ty.null, "null"),
    ] {
        if seen {
            union.push(name.to_string());
        }
    }

    if union.is_empty() {
        union.push("unknown".to_string());
    }
    union
}

fn render_object(object: &Object, depth: usize) -> String {
    let fields = match object {
        Object::Map(values) => return format!("Record<string, {}>", render_type(values, depth)),
        Object::Fields(fields) if fields.is_empty() => {
            return "Record<string, unknown>".to_string();
        }
        Object::Fields(fields) => fields,
    };

    let indent = "  ".repeat(depth);
    let mut text = "{\n".to_string();
    for (name, field) in fields {
        let name = property_name(name);
        let mark = if field.optional { "?" } else { "" };
        let ty = render_type(&field.ty, depth + 1);
        text.push_str(&format!("{indent}  {name}{mark}: {ty};\n"));
    }
    text.push_str(&format!("{indent}}}"));
    text
}

/// Builds a function name, so `GET /users/{id}` becomes `getUsersById`.
fn function_name(method: &str, path: &str) -> String {
    let method = words(method).to_ascii_lowercase();
    let method = if method.starts_with(|c: char| c.is_ascii_alphabetic()) {
        method
    } else {
        "call".to_string()
    };
    let path = words(&path.replace("{id}", "by-id"));
    let path = if path.is_empty() { "Root" } else { &path };
    format!("{method}{path}")
}

/// Joins the letters and digits of a text, so `log-in` becomes `LogIn`.
fn words(text: &str) -> String {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .map(capitalize)
        .collect()
}

fn capitalize(word: &str) -> String {
    let mut characters = word.chars();
    match characters.next() {
        Some(first) => first.to_ascii_uppercase().to_string() + characters.as_str(),
        None => String::new(),
    }
}

/// Adds a number when a name is already taken: `getUsers`, `getUsers2`.
fn unique(name: String, used: &mut BTreeSet<String>) -> String {
    let mut candidate = name.clone();
    let mut number = 2;
    while !used.insert(candidate.clone()) {
        candidate = format!("{name}{number}");
        number += 1;
    }
    candidate
}

/// If a path part is an ID, returns what follows it: nothing, or a file
/// ending such as `.json`.
fn after_id(part: &str) -> Option<&str> {
    part.strip_prefix("{id}")
        .filter(|ending| ending.is_empty() || ending.starts_with('.'))
}

/// Names the IDs in a path: `id`, then `id2`, `id3` and so on.
fn id_names(path: &str) -> Vec<String> {
    let count = path.split('/').filter_map(after_id).count();
    (1..=count)
        .map(|number| match number {
            1 => "id".to_string(),
            _ => format!("id{number}"),
        })
        .collect()
}

/// Writes TypeScript that builds the path, such as
/// `"/users/" + encodeURIComponent(args.id)`.
fn path_expression(path: &str) -> String {
    let mut names = id_names(path).into_iter();
    let mut pieces = Vec::new();
    let mut fixed = String::new();
    for (index, part) in path.split('/').enumerate() {
        if index > 0 {
            fixed.push('/');
        }
        if let Some(ending) = after_id(part)
            && let Some(name) = names.next()
        {
            pieces.push(quote(&fixed));
            pieces.push(format!("encodeURIComponent(args.{name})"));
            fixed = ending.to_string();
        } else {
            fixed.push_str(part);
        }
    }
    if !fixed.is_empty() {
        pieces.push(quote(&fixed));
    }
    pieces.join(" + ")
}

/// A JSON string is also a valid TypeScript string, with everything escaped.
fn quote(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// Leaves simple names bare and puts quotes around all others.
pub fn property_name(name: &str) -> String {
    let simple = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
    let bare = name.chars().all(simple) && !name.starts_with(|c: char| c.is_ascii_digit());
    if bare && !name.is_empty() {
        name.to_string()
    } else {
        quote(name)
    }
}

/// Stops a recorded text from ending the comment it is placed in.
fn comment(text: &str) -> String {
    text.replace("*/", "* /")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ts(value: serde_json::Value) -> String {
        render_type(&Type::of(&value), 0)
    }

    #[test]
    fn writes_simple_types() {
        assert_eq!(ts(json!("x")), "string");
        assert_eq!(ts(json!(null)), "null");
        assert_eq!(ts(json!([])), "unknown[]");
        assert_eq!(ts(json!([1, null])), "(number | null)[]");
        assert_eq!(
            ts(json!([{"a": [1, null]}])),
            "{\n  a: (number | null)[];\n}[]"
        );
        assert_eq!(ts(json!({})), "Record<string, unknown>");
        assert_eq!(ts(json!({"12": true})), "Record<string, boolean>");
        assert_eq!(render_type(&Type::default(), 0), "unknown");
    }

    #[test]
    fn quotes_keys_that_are_not_names() {
        assert_eq!(
            ts(json!({"ok": 1, "first-name": 1, "a\"b": 1, "1a": 1})),
            "{\n  \"1a\": number;\n  \"a\\\"b\": number;\n  \"first-name\": number;\n  ok: number;\n}"
        );
    }

    #[test]
    fn names_functions_after_method_and_path() {
        assert_eq!(function_name("GET", "/users/{id}"), "getUsersById");
        assert_eq!(function_name("POST", "/api/v1/log-in"), "postApiV1LogIn");
        assert_eq!(function_name("DELETE", "/"), "deleteRoot");
        assert_eq!(function_name("", "/x"), "callX");
    }

    #[test]
    fn repeated_names_get_a_number() {
        let mut used = BTreeSet::from(["getA2".to_string()]);
        assert_eq!(unique("getA".to_string(), &mut used), "getA");
        assert_eq!(unique("getA".to_string(), &mut used), "getA3");
    }

    #[test]
    fn builds_paths_from_escaped_pieces() {
        assert_eq!(path_expression("/users"), "\"/users\"");
        assert_eq!(
            path_expression("/a/{id}/b/{id}"),
            "\"/a/\" + encodeURIComponent(args.id) + \"/b/\" + encodeURIComponent(args.id2)"
        );
        assert_eq!(
            path_expression("/t/{id}.json"),
            "\"/t/\" + encodeURIComponent(args.id) + \".json\""
        );
    }
}
