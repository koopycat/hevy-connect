//! Native set analysis over a single live scan or an offline full export.
mod aggregate;
mod rows;

use crate::{
    args::{self, OUTPUT},
    client::Client,
    config::Environment,
    error::{Error, Result},
    input::read_export,
    list,
    output::{OutputOptions, project_fields},
    resource,
    time::validate_date,
};
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Rows,
    Sessions,
    Summary,
    Weekly,
    Muscles,
}

fn templates(input: &Value) -> Result<HashMap<&str, &str>> {
    let list = input
        .as_array()
        .or_else(|| {
            input
                .get("results")
                .unwrap_or(&input["exercise_templates"])
                .as_array()
        })
        .ok_or_else(|| Error::validation("Expected exercise list JSON for --templates."))?;
    let mut map = HashMap::new();
    for record in list {
        if let (Some(id), Some(muscle)) = (
            record["id"].as_str(),
            record
                .get("primaryMuscle")
                .unwrap_or(&record["primary_muscle_group"])
                .as_str(),
        ) {
            map.insert(id, muscle);
        }
    }
    if !list.is_empty() && map.is_empty() {
        return Err(Error::validation(
            "Include id and primaryMuscle in --templates.",
        ));
    }
    Ok(map)
}

pub fn run(env: &Environment, mode: &str, rest: &[String]) -> Result<String> {
    let mode = match mode {
        "rows" => Mode::Rows,
        "summary" => Mode::Summary,
        "sessions" => Mode::Sessions,
        "weekly" => Mode::Weekly,
        "muscles" => Mode::Muscles,
        _ => {
            return Err(Error::validation(
                "Expected stats rows, sessions, summary, weekly or muscles.",
            ));
        }
    };
    let args = args::parse(
        rest,
        &[
            OUTPUT,
            &["file", "since", "until", "template", "templates", "limit"],
        ],
    )?;
    args.expect_positionals(0, "hevy-axi stats <mode> [flags]")?;
    let options = OutputOptions::from_args(&args)?;
    let limit = args.positive_integer("limit")?.map(|n| n as usize);
    let since = args.value("since").map(validate_date).transpose()?;
    let until = args.value("until").map(validate_date).transpose()?;
    if matches!((since,until),(Some(a),Some(b)) if a>b) {
        return Err(Error::validation("--since must not be later than --until."));
    }
    let source = args.value("file");
    let lookup = args.value("templates");
    if source == Some("-") && lookup == Some("-") {
        return Err(Error::validation("Only one input can use stdin."));
    }
    if mode == Mode::Muscles && source.is_some() && lookup.is_none() {
        return Err(Error::validation(
            "Offline stats muscles requires --templates <path>.",
        ));
    }
    let mut template_data = lookup.map(|file| read_export(file, &env.cwd)).transpose()?;
    let data = if let Some(file) = source {
        read_export(file, &env.cwd)?
    } else {
        let client = Client::configured(env)?;
        let live = |name: &str| list::all(&client, resource::find(name).expect("known resource"));
        if mode == Mode::Muscles && template_data.is_none() {
            template_data = Some(Value::Array(live("exercise")?));
        }
        Value::Array(live("workout")?)
    };
    let muscles = template_data.as_ref().map(templates).transpose()?;
    let mut rows = rows::parse(&data, muscles.as_ref()).map_err(|e| {
        if source.is_some() {
            Error::validation(e.message.clone())
        } else {
            e
        }
    })?;
    rows.retain(|r| {
        args.value("template").is_none_or(|id| id == r.template)
            && since.is_none_or(|date| r.date.as_str() >= date)
            && until.is_none_or(|date| r.date.as_str() <= date)
    });
    rows.sort_by_key(|r| (r.start, r.workout, r.position, r.index));
    // Do not materialize the entire set history for a small rows --limit.
    let mut records = aggregate::records(mode, &rows, limit.unwrap_or(usize::MAX));
    let total = if mode == Mode::Rows {
        rows.len()
    } else {
        records.len()
    };
    if let Some(n) = limit {
        records.truncate(n);
    }
    let count = records.len();
    let mut results = Value::Array(records);
    if let Some(fields) = &options.fields
        && count > 0
    {
        results = project_fields(&results, fields, None)?;
    }
    let mut report = json!({
        "resultCount": count, "totalCount": total, "empty": count==0, "hasMore": count<total
    });
    report["results"] = results;
    Ok(options.render(report))
}
