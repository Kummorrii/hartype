//! Turns recorded requests into a sorted list of API endpoints.

use std::collections::{BTreeMap, BTreeSet};

use crate::har::Entry;

/// What makes two requests "the same endpoint".
/// The derived ordering compares method first, then host, then path.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EndpointKey {
    pub method: String,
    pub host: String,
    pub path: String,
}

/// What we learned about one endpoint.
#[derive(Debug, Default)]
pub struct EndpointStats {
    pub statuses: BTreeSet<i64>,
    pub calls: usize,
}

/// Groups the JSON requests by endpoint. A `BTreeMap` keeps its keys sorted,
/// so the same recording always gives the same order.
pub fn collect(entries: &[Entry]) -> BTreeMap<EndpointKey, EndpointStats> {
    let mut endpoints: BTreeMap<EndpointKey, EndpointStats> = BTreeMap::new();

    for entry in entries {
        if !is_json(&entry.response.content.mime_type) {
            continue;
        }
        let Some((host, path)) = split_url(&entry.request.url) else {
            continue;
        };

        let key = EndpointKey {
            method: entry.request.method.to_ascii_uppercase(),
            host,
            path: path_template(&path),
        };
        let stats = endpoints.entry(key).or_default();
        stats.statuses.insert(entry.response.status);
        stats.calls += 1;
    }

    endpoints
}

/// Lays the endpoints out as a text table with aligned columns.
pub fn render_table(endpoints: &BTreeMap<EndpointKey, EndpointStats>) -> String {
    if endpoints.is_empty() {
        return "No JSON endpoints found.\n".to_string();
    }

    let mut rows = vec![["METHOD", "HOST", "PATH", "STATUS", "CALLS"].map(String::from)];
    for (key, stats) in endpoints {
        let statuses: Vec<String> = stats.statuses.iter().map(i64::to_string).collect();
        rows.push([
            key.method.clone(),
            key.host.clone(),
            key.path.clone(),
            statuses.join(","),
            stats.calls.to_string(),
        ]);
    }

    // Each column is as wide as its longest cell.
    let mut widths = [0; 5];
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }

    let mut table = String::new();
    for row in &rows {
        let cells: Vec<String> = row
            .iter()
            .zip(widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect();
        table.push_str(cells.join("  ").trim_end());
        table.push('\n');
    }
    table
}

/// True for `application/json` and types ending in `+json`.
/// Anything after `;`, such as `charset=utf-8`, is ignored.
fn is_json(mime_type: &str) -> bool {
    let essence = mime_type.split(';').next().unwrap_or_default();
    let essence = essence.trim().to_ascii_lowercase();
    essence == "application/json" || essence == "text/json" || essence.ends_with("+json")
}

/// Splits a web address into host and path. The query, the fragment and any
/// `user:password@` part are dropped here, because they can hold secrets.
fn split_url(url: &str) -> Option<(String, String)> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let rest = rest.split(['?', '#']).next()?;

    let (authority, path) = match rest.find('/') {
        Some(slash) => rest.split_at(slash),
        None => (rest, "/"),
    };
    let host = authority.rsplit('@').next()?;
    if host.is_empty() {
        return None;
    }

    Some((host.to_ascii_lowercase(), path.to_string()))
}

/// Replaces every ID in a path, so `/users/12` becomes `/users/{id}`.
fn path_template(path: &str) -> String {
    path.split('/')
        .map(|segment| if is_id(segment) { "{id}" } else { segment })
        .collect::<Vec<_>>()
        .join("/")
}

/// True for whole numbers and UUIDs.
fn is_id(segment: &str) -> bool {
    let is_number = !segment.is_empty() && segment.chars().all(|c| c.is_ascii_digit());
    is_number || is_uuid(segment)
}

/// A UUID is hex digits in groups of 8, 4, 4, 4 and 12, joined by dashes.
fn is_uuid(segment: &str) -> bool {
    let groups: Vec<&str> = segment.split('-').collect();
    let lengths: Vec<usize> = groups.iter().map(|group| group.len()).collect();
    lengths == [8, 4, 4, 4, 12]
        && groups
            .iter()
            .all(|group| group.chars().all(|c| c.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_json_types() {
        assert!(is_json("application/json"));
        assert!(is_json("Application/JSON; charset=utf-8"));
        assert!(is_json("application/problem+json"));
        assert!(!is_json("text/html"));
        assert!(!is_json("application/jsonp"));
        assert!(!is_json(""));
        assert!(is_json("text/json"));
    }

    #[test]
    fn only_whole_numbers_and_uuids_are_ids() {
        assert!(is_id("12"));
        assert!(is_id("3f2b8c1e-0000-4000-8000-1234567890ab"));
        assert!(is_id("3F2B8C1E-0000-4000-8000-1234567890AB"));
        assert!(!is_id(""));
        assert!(!is_id("v1"));
        assert!(!is_id("1.5"));
        assert!(!is_id("3f2b8c1e-0000-4000-8000-1234567890zz"));
        assert!(!is_id("3f2b8c1e00004000800012345678-90ab-00"));
    }

    #[test]
    fn splits_urls_into_host_and_path() {
        let pair = |host: &str, path: &str| Some((host.to_string(), path.to_string()));

        assert_eq!(split_url("https://a.test/x?q=1"), pair("a.test", "/x"));
        assert_eq!(split_url("https://a.test/x#part"), pair("a.test", "/x"));
        assert_eq!(
            split_url("http://me:pw@A.test:80/x"),
            pair("a.test:80", "/x")
        );
        assert_eq!(split_url("https://a.test"), pair("a.test", "/"));
        assert_eq!(split_url("https://a.test?q=1"), pair("a.test", "/"));
        assert_eq!(
            split_url("https://a.test/x?mail=b@c.test"),
            pair("a.test", "/x")
        );
        assert_eq!(split_url("data:application/json,{}"), None);
        assert_eq!(split_url("https:///x"), None);
    }

    #[test]
    fn replaces_every_id_in_a_path() {
        assert_eq!(path_template("/users/12/posts/7"), "/users/{id}/posts/{id}");
        assert_eq!(path_template("/v1/users"), "/v1/users");
        assert_eq!(path_template("/"), "/");
    }
}
