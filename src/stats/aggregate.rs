use super::{Mode, rows::Row};
use crate::wire::number;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

fn rounded(value: f64) -> Value {
    number((value * 10.).round() / 10.)
}
fn label(row: &Row) -> String {
    format!(
        "{}x{}",
        number(row.weight.expect("weighted set")),
        row.reps
            .map_or_else(|| "?".to_owned(), |n| number(n).to_string())
    )
}

fn detail(row: &Row) -> Value {
    json!({
        "startTime": row.start.to_rfc3339(),
        "localDate": row.date,
        "workoutId": row.workout,
        "workoutTitle": row.workout_title,
        "workoutMin": row.minutes.map(rounded),
        "exerciseIndex": row.position,
        "exerciseTemplateId": row.template,
        "exerciseTitle": row.title,
        "primaryMuscle": row.muscle,
        "setIndex": row.index,
        "setType": row.kind,
        "weightKg": row.set["weight_kg"],
        "reps": row.set["reps"],
        "distanceMeters": row.set["distance_meters"],
        "durationSeconds": row.set["duration_seconds"],
        "rpe": row.set["rpe"],
        "customMetric": row.set["custom_metric"],
        "volumeKg": row.volume.map(rounded),
        "e1rmKg": row.estimate.map(rounded)
    })
}

#[derive(Default)]
struct Group<'a> {
    spans: BTreeMap<&'a str, Option<f64>>,
    sets: usize,
    reps: f64,
    volume: f64,
    heaviest: Option<&'a Row<'a>>,
    best: Option<&'a Row<'a>>,
    most: Option<&'a Row<'a>>,
    latest_title: Option<&'a str>,
    last_date: &'a str,
}

impl<'a> Group<'a> {
    fn add(&mut self, row: &'a Row<'a>) {
        self.spans.insert(row.workout, row.minutes);
        if row.kind == "warmup" {
            return;
        }
        self.sets += 1;
        self.reps += row.reps.unwrap_or_default();
        self.volume += row.volume.unwrap_or_default();
        self.last_date = &row.date;
        self.latest_title = row.title.or(self.latest_title);
        if row.weight.is_some()
            && self.heaviest.is_none_or(|old| {
                (row.weight, row.reps.unwrap_or_default())
                    > (old.weight, old.reps.unwrap_or_default())
            })
        {
            self.heaviest = Some(row);
        }
        if row.estimate > self.best.and_then(|r| r.estimate) {
            self.best = Some(row);
        }
        if row.reps > self.most.and_then(|r| r.reps) {
            self.most = Some(row);
        }
    }

    fn finish(self, mode: Mode, first: &Row) -> Value {
        let mut value = match mode {
            Mode::Weekly => {
                let minutes = self.spans.values().flatten().copied().reduce(|a, b| a + b);
                json!({"week": first.week, "workouts": self.spans.len(), "trainingMin": minutes.map(rounded)})
            }
            Mode::Muscles => json!({
                "week": first.week, "primaryMuscle": first.muscle.unwrap_or("unknown"),
                "sessions": self.spans.len()
            }),
            Mode::Sessions | Mode::Summary => {
                let mut record = json!({
                    "exerciseTemplateId": first.template,
                    "exerciseTitle": self.latest_title,
                    "primaryMuscle": first.muscle,
                    "bestE1rmKg": self.best.and_then(|r| r.estimate).map(rounded),
                    "maxReps": self.most.and_then(|r| r.reps).map(number)
                });
                if mode == Mode::Sessions {
                    record["localDate"] = json!(first.date);
                    record["workoutId"] = json!(first.workout);
                    record["topSet"] = json!(self.heaviest.map(label));
                } else {
                    record["sessions"] = json!(self.spans.len());
                    record["heaviestSet"] = json!(self.heaviest.map(label));
                    record["heaviestDate"] = json!(self.heaviest.map(|r| &r.date));
                    record["bestE1rmSet"] = json!(self.best.map(label));
                    record["bestE1rmDate"] = json!(self.best.map(|r| &r.date));
                    record["maxRepsDate"] = json!(self.most.map(|r| &r.date));
                    record["firstDate"] = json!(first.date);
                    record["lastDate"] = json!(self.last_date);
                }
                record
            }
            Mode::Rows => unreachable!("rows are not aggregated"),
        };
        value["workingSets"] = json!(self.sets);
        value["totalReps"] = number(self.reps);
        value["volumeKg"] = rounded(self.volume);
        value
    }
}

pub(super) fn records(mode: Mode, rows: &[Row], limit: usize) -> Vec<Value> {
    if mode == Mode::Rows {
        return rows.iter().take(limit).map(detail).collect();
    }
    // Preserve first-seen order for sessions and ties within the same week.
    let mut positions = HashMap::new();
    let mut groups = Vec::new();
    for row in rows {
        if mode != Mode::Weekly && row.kind == "warmup" {
            continue;
        }
        let key = match mode {
            Mode::Sessions => (row.workout, row.template),
            Mode::Summary => ("", row.template),
            Mode::Weekly => (row.week.as_str(), ""),
            Mode::Muscles => (row.week.as_str(), row.muscle.unwrap_or("unknown")),
            Mode::Rows => unreachable!(),
        };
        let pos = *positions.entry(key).or_insert_with(|| {
            groups.push((row, Group::default()));
            groups.len() - 1
        });
        groups[pos].1.add(row);
    }
    let mut out: Vec<_> = groups
        .into_iter()
        .map(|(first, group)| group.finish(mode, first))
        .collect();
    match mode {
        Mode::Summary => out.sort_by(|a, b| {
            b["sessions"]
                .as_u64()
                .cmp(&a["sessions"].as_u64())
                .then_with(|| {
                    a["exerciseTitle"]
                        .as_str()
                        .cmp(&b["exerciseTitle"].as_str())
                })
        }),
        Mode::Muscles => out.sort_by(|a, b| {
            a["week"]
                .as_str()
                .cmp(&b["week"].as_str())
                .then_with(|| b["workingSets"].as_u64().cmp(&a["workingSets"].as_u64()))
        }),
        _ => {}
    }
    out
}
