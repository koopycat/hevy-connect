//! Use the bundled contract to validate response paths before a write.
//! Tests also check the CLI tables against this same snapshot.
use std::sync::LazyLock;

#[cfg(test)]
use serde_json::Map;
use serde_json::Value;

static DOC: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../docs/hevy-openapi.json")).expect("the capture is JSON")
});

pub fn doc() -> &'static Value {
    &DOC
}

/// Follow a local `$ref`; any other schema is returned as given.
pub fn resolve(schema: &'static Value) -> &'static Value {
    match schema["$ref"].as_str() {
        Some(reference) => {
            let name = reference
                .strip_prefix("#/components/schemas/")
                .unwrap_or_else(|| panic!("unsupported reference {reference}"));
            &DOC["components"]["schemas"][name]
        }
        None => schema,
    }
}

#[cfg(test)]
pub fn schema(name: &str) -> &'static Value {
    let found = &DOC["components"]["schemas"][name];
    assert!(!found.is_null(), "schema {name} is gone from the capture");
    found
}

/// The properties of an object schema.
#[cfg(test)]
pub fn properties(schema: &'static Value) -> &'static Map<String, Value> {
    resolve(schema)["properties"]
        .as_object()
        .expect("an object schema with properties")
}

/// One property of an object schema, with `$ref` followed.
#[cfg(test)]
pub fn property(schema: &'static Value, name: &str) -> Option<&'static Value> {
    properties(schema).get(name).map(resolve)
}

/// The element schema of an array schema.
#[cfg(test)]
pub fn items(schema: &'static Value) -> &'static Value {
    resolve(&resolve(schema)["items"])
}

/// Resolve only the requested path. Arrays project over their elements.
pub fn has_result_field(method: &str, path: &str, field: &str) -> bool {
    let method = method.to_ascii_lowercase();
    let Some(responses) = doc()["paths"].as_object().and_then(|paths| {
        paths.iter().find_map(|(template, operations)| {
            let mut actual = path.split('/');
            let matches = template.split('/').all(|segment| {
                actual
                    .next()
                    .is_some_and(|s| segment.starts_with('{') || segment == s)
            }) && actual.next().is_none();
            if matches {
                operations[&method]["responses"].as_object()
            } else {
                None
            }
        })
    }) else {
        return false;
    };
    responses.iter().any(|(status, response)| {
        if !status.starts_with('2') {
            return false;
        }
        let mut schema = resolve(&response["content"]["application/json"]["schema"]);
        for segment in field.split('.') {
            if schema["type"] == "array" {
                schema = resolve(&schema["items"]);
            }
            let Some(next) = schema["properties"].get(segment) else {
                return false;
            };
            schema = resolve(next);
        }
        true
    })
}
