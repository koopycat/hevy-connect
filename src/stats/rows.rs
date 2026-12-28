use crate::{
    error::{Error, Result},
    time::parse_timestamp,
    wire::{array, safe_integer},
};
use chrono::{DateTime, Local, Utc};
use serde_json::Value;
use std::collections::HashMap;

pub(super) struct Row<'a> {
    pub start: DateTime<Utc>,
    pub date: String,
    pub week: String,
    pub minutes: Option<f64>,
    pub workout: &'a str,
    pub workout_title: Option<&'a str>,
    pub template: &'a str,
    pub title: Option<&'a str>,
    pub position: u64,
    pub index: u64,
    pub kind: &'a str,
    pub set: &'a Value,
    pub muscle: Option<&'a str>,
    pub weight: Option<f64>,
    pub reps: Option<f64>,
    pub volume: Option<f64>,
    pub estimate: Option<f64>,
}

fn text<'a>(item: &'a Value, key: &str) -> Result<&'a str> {
    item[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            Error::protocol(format!(
                "Missing {key}. Use --full --json workout or exercise history data."
            ))
        })
}

fn metric(set: &Value, key: &str) -> Result<Option<f64>> {
    match &set[key] {
        Value::Null => Ok(None),
        v => v
            .as_f64()
            .map(Some)
            .ok_or_else(|| Error::protocol(format!("Invalid set metric {key}."))),
    }
}

struct Session<'a> {
    start: DateTime<Utc>,
    minutes: Option<f64>,
    id: &'a str,
    title: Option<&'a str>,
}

impl<'a> Session<'a> {
    fn new(item: &'a Value, history: bool) -> Result<Self> {
        let (start, end, id, title) = if history {
            (
                "workout_start_time",
                "workout_end_time",
                "workout_id",
                "workout_title",
            )
        } else {
            ("start_time", "end_time", "id", "title")
        };
        let start = parse_timestamp(text(item, start)?)
            .ok_or_else(|| Error::protocol("Invalid workout start time."))?;
        let minutes = item[end]
            .as_str()
            .and_then(parse_timestamp)
            .filter(|end| *end >= start)
            .map(|end| (end - start).num_milliseconds() as f64 / 60000.);
        Ok(Self {
            start,
            minutes,
            id: text(item, id)?,
            title: item[title].as_str(),
        })
    }

    fn row(
        &self,
        exercise: &'a Value,
        set: &'a Value,
        position: u64,
        index: u64,
        history: bool,
    ) -> Result<Row<'a>> {
        let weight = metric(set, "weight_kg")?;
        let reps = metric(set, "reps")?;
        let volume = weight.zip(reps).map(|(w, r)| w * r);
        let estimate = weight
            .zip(reps)
            .filter(|(w, r)| *w > 0. && (1.0..=12.0).contains(r))
            .map(|(w, r)| if r == 1. { w } else { w * (1. + r / 30.) });
        let local = self.start.with_timezone(&Local);
        Ok(Row {
            start: self.start,
            date: local.date_naive().to_string(),
            week: local.format("%G-W%V").to_string(),
            minutes: self.minutes,
            workout: self.id,
            workout_title: self.title,
            template: text(exercise, "exercise_template_id")?,
            title: exercise["title"].as_str(),
            position,
            index,
            kind: text(set, if history { "set_type" } else { "type" })?,
            set,
            muscle: None,
            weight,
            reps,
            volume,
            estimate,
        })
    }
}

fn workout<'a>(item: &'a Value, rows: &mut Vec<Row<'a>>) -> Result<()> {
    let session = Session::new(item, false)?;
    for (i, exercise) in array(item.get("exercises"), "workout exercises")?
        .iter()
        .enumerate()
    {
        let position = safe_integer(exercise.get("index")).unwrap_or(i as u64);
        for (j, set) in array(exercise.get("sets"), "exercise sets")?
            .iter()
            .enumerate()
        {
            rows.push(session.row(
                exercise,
                set,
                position,
                safe_integer(set.get("index")).unwrap_or(j as u64),
                false,
            )?);
        }
    }
    Ok(())
}

pub(super) fn parse<'a>(
    data: &'a Value,
    muscles: Option<&HashMap<&str, &'a str>>,
) -> Result<Vec<Row<'a>>> {
    let mut rows = Vec::new();
    if let Some(history) = data["exercise_history"].as_array() {
        let mut counts = HashMap::new();
        for entry in history {
            let session = Session::new(entry, true)?;
            let index = counts.entry(session.id).or_insert(0);
            rows.push(session.row(entry, entry, 0, *index, true)?);
            *index += 1;
        }
    } else if let Some(events) = data["events"].as_array() {
        for event in events {
            if event["type"] != "deleted" {
                workout(&event["workout"], &mut rows)?;
            }
        }
    } else if let Some(items) = data.as_array().or_else(|| data["workouts"].as_array()) {
        for item in items {
            workout(item, &mut rows)?;
        }
    } else if data["exercises"].is_array() {
        workout(data, &mut rows)?;
    } else {
        return Err(Error::protocol(
            "Expected workout, events or exercise history data from --full --json.",
        ));
    }
    if let Some(map) = muscles {
        for row in &mut rows {
            row.muscle = map.get(row.template).copied();
        }
    }
    Ok(rows)
}
