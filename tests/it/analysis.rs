use crate::common::{Cli, Mock, Reply};
use serde_json::{Value, json};
const WORKOUTS: &str = include_str!("../fixtures/analysis/workouts.json");
const SINGLE: &str = include_str!("../fixtures/analysis/workout-view.json");
const ROUTINE: &str = include_str!("../fixtures/analysis/routine-view.json");
const HISTORY: &str = include_str!("../fixtures/analysis/history.json");
const COMPACT: &str = include_str!("../fixtures/analysis/compact-view.json");
const TEMPLATES: &str = include_str!("../fixtures/analysis/templates.json");

fn offline() -> Cli {
    Cli::new().without_key().with_env("TZ", "Europe/Berlin")
}
fn stats(mode: &str, input: &str, flags: &[&str]) -> Value {
    let mut args = vec!["stats", mode, "--file", "-", "--json"];
    args.extend(flags);
    let out = offline().run_with_stdin(&args, input);
    assert_eq!(out.code, 0, "{}", out.stdout);
    out.json()
}

#[test]
fn stats_match_the_synthetic_reference_calculations() {
    let rows = stats("rows", WORKOUTS, &[]);
    assert_eq!(rows["totalCount"], 8);
    let limited = stats("rows", WORKOUTS, &["--limit", "1", "--fields", "setType"]);
    assert_eq!(limited["totalCount"], 8);
    assert_eq!(limited["results"], json!([{"setType":"warmup"}]));
    assert_eq!(rows["results"][0]["setType"], "warmup");
    assert_eq!(rows["results"][0]["e1rmKg"], 53.3);
    let sessions = stats("sessions", WORKOUTS, &["--template", "TPL-A"]);
    assert_eq!(sessions["totalCount"], 2);
    let first = &sessions["results"][0];
    assert_eq!(first["workingSets"], 2);
    assert_eq!(first["topSet"], "100x5");
    assert_eq!(first["bestE1rmKg"], 116.7);
    assert_eq!(sessions["results"][1]["volumeKg"], 412.5);
    let summary = stats("summary", WORKOUTS, &["--limit", "1"]);
    assert_eq!(summary["hasMore"], true);
    let top = &summary["results"][0];
    assert_eq!(top["heaviestSet"], "105x1");
    assert_eq!(top["bestE1rmSet"], "100x5");
    assert_eq!(top["maxReps"], 8);
    assert_eq!(top["volumeKg"], 1632.5);
    let weekly = stats("weekly", WORKOUTS, &[]);
    assert_eq!(
        weekly["results"],
        json!([
 {"week":"2026-W37","workouts":1,"workingSets":4,"totalReps":31,"volumeKg":1220,"trainingMin":60},
 {"week":"2026-W38","workouts":1,"workingSets":3,"totalReps":4,"volumeKg":412.5,"trainingMin":45}])
    );
    let filtered = stats(
        "summary",
        HISTORY,
        &["--fields", "sessions,volumeKg,heaviestSet"],
    );
    assert_eq!(
        filtered["results"],
        json!([{"sessions":2,"volumeKg":605,"heaviestSet":"105x1"}])
    );
    let cli = offline();
    cli.file("templates.json", TEMPLATES, 0o600);
    let muscles = cli
        .run_with_stdin(
            &[
                "stats",
                "muscles",
                "--file",
                "-",
                "--templates",
                "templates.json",
                "--json",
            ],
            WORKOUTS,
        )
        .json();
    assert_eq!(muscles["resultCount"], 4);
    assert_eq!(muscles["results"][0]["primaryMuscle"], "chest");
    assert_eq!(muscles["results"][0]["volumeKg"], 1220);
}

#[test]
fn local_boundaries_events_and_unsupported_rep_ranges() {
    let mut workout: Value = serde_json::from_str(SINGLE).unwrap();
    workout["start_time"] = json!("2024-12-29T23:30:00Z");
    workout["end_time"] = json!("2024-12-30T00:30:00Z");
    workout["exercises"][0]["sets"][0]["reps"] = json!(13);
    let input =
        json!({"events":[{"type":"deleted"},{"type":"updated","workout":workout}]}).to_string();
    let weekly = stats(
        "weekly",
        &input,
        &["--since", "2024-12-30", "--until", "2024-12-30"],
    );
    assert_eq!(weekly["results"][0]["week"], "2025-W01");
    assert_eq!(weekly["results"][0]["trainingMin"], 60);
    assert_eq!(
        stats("weekly", &input, &["--until", "2024-12-29"])["empty"],
        true
    );
    let rows = stats("rows", &input, &[]);
    assert_eq!(rows["results"][0]["exerciseTemplateId"], "TPL-D");
    assert_eq!(rows["results"][2]["e1rmKg"], Value::Null);
    let summer = input
        .replace("2024-12-29T23:30", "2026-07-05T22:30")
        .replace("2024-12-30T00:30", "2026-07-05T23:30");
    assert_eq!(
        stats("rows", &summer, &[])["results"][0]["localDate"],
        "2026-07-06"
    );
}

#[test]
fn live_muscles_reads_each_page_once() {
    let mock = Mock::start(|r| {
        if r.target.starts_with("/v1/exercise_templates") {
            return Reply::json(
                200,
                &json!({"page":1,"page_count":1,"exercise_templates":[{"id":"TPL-A","primary_muscle_group":"chest"}]}),
            );
        }
        let page = if r.target.contains("page=1&") { 1 } else { 2 };
        let fixtures: Value = serde_json::from_str(WORKOUTS).unwrap();
        Reply::json(
            200,
            &json!({"page":page,"page_count":2,"workouts":[fixtures["workouts"][page-1]]}),
        )
    });
    let result = Cli::against(&mock)
        .with_env("TZ", "UTC")
        .run(&["stats", "muscles", "--template", "TPL-A", "--json"])
        .json();
    assert_eq!(result["totalCount"], 2);
    assert_eq!(result["results"][1]["primaryMuscle"], "chest");
    assert_eq!(
        mock.targets(),
        [
            "GET /v1/exercise_templates?page=1&pageSize=100",
            "GET /v1/workouts?page=1&pageSize=10",
            "GET /v1/workouts?page=2&pageSize=10"
        ]
    );
}

#[test]
fn invalid_options_and_offline_inputs_make_no_requests() {
    let mock = Mock::start(|_| Reply::text(500, "unexpected"));
    let cli = Cli::against(&mock);
    for args in [
        vec!["stats", "weekly", "--since", "2026-02-30"],
        vec![
            "stats",
            "weekly",
            "--until",
            "2026-01-01",
            "--since",
            "2026-02-01",
        ],
        vec!["stats", "rows", "--file", "-"],
        vec!["stats", "muscles", "--file", "-"],
        vec![
            "routine",
            "export",
            "id",
            "--notes",
            "test",
            "--clear-notes",
        ],
        vec!["workout", "export", "id", "--file", "-"],
        vec!["workout", "export", "--file", "-", "--private", "yes"],
    ] {
        assert_eq!(cli.run_with_stdin(&args, COMPACT).code, 2);
    }
    assert!(mock.requests().is_empty());
}

#[test]
fn exports_require_missing_choices_and_round_trip_through_update_preview() {
    let cli = offline();
    for (kind, input, flag, choice) in [
        ("workout", SINGLE, "--private", "no"),
        ("routine", ROUTINE, "--notes", "Example"),
    ] {
        assert_eq!(
            cli.run_with_stdin(&[kind, "export", "--file", "-"], input)
                .code,
            2
        );
        let result = cli.run_with_stdin(&[kind, "export", "--file", "-", flag, choice], input);
        assert_eq!(result.code, 0);
        let body = result.json();
        let first = &body[kind]["exercises"][0];
        assert!(first.get("index").is_none());
        assert_eq!(first["exercise_template_id"], "TPL-D");
        if kind == "workout" {
            assert_eq!(body[kind]["is_private"], false);
            assert_eq!(first["sets"][0]["type"], "warmup");
            assert_eq!(first["sets"][1]["rpe"], 8);
            assert_eq!(body[kind]["exercises"][1]["superset_id"], 0);
        } else {
            assert_eq!(body[kind]["folder_id"], 7);
            assert_eq!(first["rest_seconds"], 180);
            assert_eq!(first["sets"][0]["rep_range"], json!({"start":4,"end":6}));
        }
        let preview = cli.run_with_stdin(
            &[
                kind,
                "update",
                "example",
                "--file",
                "-",
                "--dry-run",
                "--full",
                "--json",
            ],
            &result.stdout,
        );
        assert_eq!(preview.json()["body"], body);
    }
    let converted = cli
        .run_with_stdin(
            &["routine", "export", "--file", "-", "--clear-notes"],
            SINGLE,
        )
        .json();
    assert!(
        converted["routine"]["exercises"][0]["sets"][1]
            .get("rpe")
            .is_none()
    );
    assert_eq!(converted["routine"]["notes"], Value::Null);
}

#[test]
fn live_export_keeps_ordered_note_contents_and_rejects_malformed_notes() {
    let mut view: Value = serde_json::from_str(ROUTINE).unwrap();
    let notes = &mut view["routine"]["exercises"][0]["pinned_notes"];
    *notes = json!([{"id":"a","content":"first"},{"content":"second","created_at":"example"}]);
    let payload = view.clone();
    let mock = Mock::start(move |_| Reply::json(200, &payload));
    let cli = Cli::against(&mock);
    let out = cli
        .run(&["routine", "export", "test", "--clear-notes"])
        .json();
    let exercise = &out["routine"]["exercises"][0];
    assert_eq!(
        exercise["pinned_notes"],
        json!([{"content":"first"},{"content":"second"}])
    );
    assert!(exercise.get("notes").is_none());
    let args = ["routine", "export", "--file", "-", "--clear-notes"];
    view["routine"]["exercises"][0]["pinned_notes"] = json!([]);
    assert_eq!(
        cli.run_with_stdin(&args, &view.to_string()).json()["routine"]["exercises"][0]["pinned_notes"],
        json!([])
    );
    for invalid in [Value::Null, json!([{}]), json!("invalid")] {
        view["routine"]["exercises"][0]["pinned_notes"] = invalid;
        assert_eq!(cli.run_with_stdin(&args, &view.to_string()).code, 2);
    }
    assert_eq!(mock.targets(), ["GET /v1/routines/test"]);
}
