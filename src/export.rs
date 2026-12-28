//! Produce a complete JSON write body without performing a mutation.
use crate::{
    args::Parsed,
    client::Client,
    config::Environment,
    error::{Error, Result},
    input,
    resource::Spec,
    wire::safe_integer,
};
use serde_json::{Value, json};

fn required<'a>(item: &'a Value, key: &str) -> Result<&'a str> {
    item[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| Error::validation(format!("Missing or invalid {key} in full export.")))
}

fn ordered<'a>(item: &'a Value, key: &str) -> Result<Vec<&'a Value>> {
    let array = item[key].as_array().ok_or_else(|| {
        Error::validation(format!("Expected {key} array. Use view --full --json."))
    })?;
    let mut list = Vec::with_capacity(array.len());
    for (pos, value) in array.iter().enumerate() {
        if !value.is_object() {
            return Err(Error::validation(format!("Invalid entry in {key}.")));
        }
        let index = match value.get("index") {
            None | Some(Value::Null) => pos as u64,
            n => safe_integer(n)
                .ok_or_else(|| Error::validation(format!("Invalid index in {key}.")))?,
        };
        list.push((index, value));
    }
    list.sort_by_key(|(index, _)| *index);
    Ok(list.into_iter().map(|(_, value)| value).collect())
}

fn exercise(item: &Value, workout: bool) -> Result<Value> {
    let mut out = json!({
        "exercise_template_id": required(item,"exercise_template_id")?,
        "superset_id": item["superset_id"]
    });
    if !workout {
        out["rest_seconds"] = item["rest_seconds"].clone();
    }
    match item.get("pinned_notes") {
        Some(Value::Array(notes)) => {
            let mut pinned = Vec::new();
            for note in notes {
                let content = required(note, "content")?;
                if content.chars().count() > 10000 {
                    return Err(Error::validation("Exercise note exceeds 10000 characters."));
                }
                pinned.push(json!({"content":content}));
            }
            out["pinned_notes"] = Value::Array(pinned);
        }
        None if item["notes"].is_null() || item["notes"].is_string() => {
            out["notes"] = item["notes"].clone()
        }
        _ => {
            return Err(Error::validation(
                "Invalid exercise notes. Refusing a lossy export.",
            ));
        }
    }
    let mut sets = Vec::new();
    for set in ordered(item, "sets")? {
        let mut entry = json!({});
        for key in [
            "type",
            "weight_kg",
            "reps",
            "distance_meters",
            "duration_seconds",
            "custom_metric",
            if workout { "rpe" } else { "rep_range" },
        ] {
            if let Some(value) = set.get(key) {
                entry[key] = value.clone();
            }
        }
        if entry.as_object().is_none_or(|o| o.is_empty()) {
            return Err(Error::validation("Set contains no writable fields."));
        }
        sets.push(entry);
    }
    out["sets"] = Value::Array(sets);
    Ok(out)
}

pub fn run(env: &Environment, spec: &Spec, args: &Parsed) -> Result<String> {
    let workout = spec.name == "workout";
    let private = match args.value("private") {
        Some("yes") => Some(true),
        Some("no") => Some(false),
        None => None,
        _ => return Err(Error::validation("--private requires yes or no.")),
    };
    if args.switch("clear-notes") && args.value("notes").is_some() {
        return Err(Error::validation("Choose either --notes or --clear-notes."));
    }
    let source = match (args.positionals.as_slice(), args.value("file")) {
        ([id], None) => {
            let path = spec.record_path(id)?;
            Client::configured(env)?.get(&path, &[])?
        }
        ([], Some(file)) => input::read_export(file, &env.cwd)?,
        _ => {
            return Err(Error::validation(
                "Export requires either one ID or --file <path|->.",
            ));
        }
    };
    if source.get("result").is_some()
        || source.get("results").is_some()
        || source.get("truncated") == Some(&Value::Bool(true))
    {
        return Err(Error::validation(
            "Expected a complete view. Use --full --json.",
        ));
    }
    let record = match (source.get("routine"), source.get("workout")) {
        (Some(r), None) if !workout => r,
        (None, Some(Value::Array(a))) if a.len() == 1 => &a[0],
        (None, Some(w)) if w.is_object() => w,
        (None, None) => &source,
        _ => {
            return Err(Error::validation(
                "Expected a single matching workout or routine.",
            ));
        }
    };
    let title = required(record, "title")?;
    let mut body = if workout {
        let privacy = private
            .or_else(|| record["is_private"].as_bool())
            .ok_or_else(|| {
                Error::validation(
                    "Supply --private yes or --private no. Hevy may omit workout privacy.",
                )
            })?;
        json!({
            "title": title, "description": record["description"],
            "start_time": required(record,"start_time")?,
            "end_time": required(record,"end_time")?,
            "is_private": privacy
        })
    } else {
        let notes = if args.switch("clear-notes") {
            Value::Null
        } else if let Some(text) = args.value("notes") {
            Value::from(text)
        } else {
            record
                .get("notes")
                .filter(|n| n.is_null() || n.is_string())
                .cloned()
                .ok_or_else(|| {
                    Error::validation(
                        "Supply --notes <text> or --clear-notes. Hevy may omit routine notes.",
                    )
                })?
        };
        json!({"title":title,"folder_id":record["folder_id"],"notes":notes})
    };
    body["exercises"] = Value::Array(
        ordered(record, "exercises")?
            .into_iter()
            .map(|item| exercise(item, workout))
            .collect::<Result<_>>()?,
    );
    let result = json!({(spec.name):body}).to_string();
    if result.len() + 1 > input::MAX_INPUT_BYTES {
        return Err(Error::validation(
            "Export exceeds the 1 MiB mutation input limit.",
        ));
    }
    Ok(result)
}
