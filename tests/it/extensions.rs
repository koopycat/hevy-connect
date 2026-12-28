use crate::common::{Cli, Mock, Reply};
use serde_json::{Value, json};

#[test]
fn notes_use_filtered_pages_wrapped_writes_and_bodyless_delete() {
    let mock = Mock::start(|r| match r.method.as_str() {
        "GET" => Reply::json(
            200,
            &json!({"page":1,"page_count":2,"pinned_notes":[{"id":"test","exercise_template_id":"sample","content":"example"}]}),
        ),
        "DELETE" => Reply::text(204, ""),
        _ => Reply::json(201, &json!({"id":"test"})),
    });
    let cli = Cli::against(&mock);
    let result = cli
        .run(&["note", "list", "--exercise", "sample", "--json"])
        .json();
    assert_eq!(result["results"][0]["exerciseTemplateId"], "sample");
    assert!(
        result["help"][0]
            .as_str()
            .unwrap()
            .contains("--exercise=sample")
    );
    for (action, input) in [
        (
            "create",
            json!({"exercise_template_id":"sample","content":"example"}),
        ),
        ("update", json!({"content":"new"})),
    ] {
        let mut args = vec!["note", action];
        if action == "update" {
            args.push("test");
        }
        args.extend(["--file", "-", "--confirm", "--json"]);
        assert_eq!(
            cli.run_with_stdin(&args, &input.to_string()).json()["status"],
            "success"
        );
        assert_eq!(
            serde_json::from_str::<Value>(&mock.requests().last().unwrap().body).unwrap(),
            json!({"pinned_note":input})
        );
    }
    assert_eq!(
        cli.run(&["note", "delete", "test", "--confirm", "--json"])
            .json()["status"],
        "success"
    );
    assert_eq!(
        mock.targets(),
        [
            "GET /v1/pinned_notes?page=1&pageSize=10&exercise_template_id=sample",
            "POST /v1/pinned_notes",
            "PUT /v1/pinned_notes/test",
            "DELETE /v1/pinned_notes/test"
        ]
    );
    assert!(mock.requests()[3].bytes.is_empty());
}

#[test]
fn notes_fail_closed_and_deletes_are_never_retried() {
    let mock = Mock::start(|_| Reply::text(503, "unavailable"));
    let cli = Cli::against(&mock);
    for flags in [
        &[][..],
        &["--confirm", "--dry-run"],
        &["--file", "-", "--confirm"],
    ] {
        let mut args = vec!["note", "delete", "test"];
        args.extend(flags);
        assert_eq!(cli.run(&args).code, 2);
    }
    assert_eq!(
        cli.run(&["note", "delete", "test", "--dry-run", "--json"])
            .json()["dryRun"],
        true
    );
    for body in [
        json!({"content":"example"}),
        json!({"exercise_template_id":"test","content":" "}),
        json!({"exercise_template_id":"test","content":"a".repeat(10001)}),
    ] {
        assert_eq!(
            cli.run_with_stdin(
                &["note", "create", "--file", "-", "--confirm"],
                &body.to_string()
            )
            .code,
            2
        );
    }
    assert!(mock.requests().is_empty());
    assert_eq!(cli.run(&["note", "delete", "test", "--confirm"]).code, 1);
    assert_eq!(mock.requests().len(), 1);
}

#[test]
fn uploads_send_raw_binary_once_and_preview_offline() {
    let mock = Mock::start(|_| Reply::text(503, "unavailable"));
    let cli = Cli::against(&mock);
    let png = b"\x89PNG\r\n\x1a\n\x00\xff";
    std::fs::write(cli.project().join("input"), png).unwrap();
    for (resource, id) in [("workout", "test"), ("measurement", "2026-01-01")] {
        let mut args = [
            resource,
            "image",
            id,
            "--file",
            "input",
            "--dry-run",
            "--json",
        ];
        let preview = cli.run(&args).json();
        assert_eq!(preview["contentType"], "image/png");
        args[5] = "--confirm";
        assert_eq!(cli.run(&args).code, 1);
    }
    assert_eq!(
        mock.targets(),
        [
            "POST /v1/workouts/test/images",
            "PUT /v1/body_measurements/2026-01-01/image"
        ]
    );
    for r in mock.requests() {
        assert_eq!(r.bytes, png);
        assert_eq!(r.headers["content-type"], "image/png");
    }
    assert_eq!(
        cli.run_with_stdin(
            &["workout", "image", "test", "--file", "-", "--confirm"],
            "unrecognized"
        )
        .code,
        2
    );
    assert_eq!(mock.requests().len(), 2);
}

#[test]
fn search_ranks_across_all_pages_once_for_multiple_queries() {
    let mock = Mock::start(|r| {
        let (page, title) = if r.target.contains("page=1&") {
            (1, "Incline Bench Press")
        } else {
            (2, "Bench Press")
        };
        Reply::json(
            200,
            &json!({"page":page,"page_count":2,"exercise_templates":[{"title":title}]}),
        )
    });
    let cli = Cli::against(&mock);
    let out = cli
        .run(&[
            "exercise",
            "search",
            "BENCH-press",
            "inc bp",
            "xyz",
            "--limit",
            "1",
            "--fields",
            "title",
            "--json",
        ])
        .json();
    let groups = &out["queries"];
    assert_eq!(groups[0]["results"], json!([{"title":"Bench Press"}]));
    assert_eq!(groups[0]["hasMore"], true);
    assert_eq!(groups[1]["results"][0]["title"], "Incline Bench Press");
    assert_eq!(groups[2]["empty"], true);
    assert_eq!(mock.requests().len(), 2);
}

#[test]
fn successful_image_uploads_accept_stdin_and_return_the_server_record() {
    let mock = Mock::start(|_| Reply::json(201, &json!({"media":[]})));
    let cli = Cli::against(&mock);
    let args = [
        "workout",
        "image",
        "test",
        "--file",
        "-",
        "--confirm",
        "--json",
    ];
    let out = cli.run_with_stdin(&args, "RIFF1234WEBP").json();
    assert_eq!(out["result"]["media"], json!([]));
    assert_eq!(mock.requests()[0].headers["content-type"], "image/webp");
}

#[test]
fn invalid_projections_never_reach_a_write() {
    let mock = Mock::start(|_| Reply::json(200, &json!({})));
    let cli = Cli::against(&mock);
    for (mut args, input, field) in [
        (vec!["note", "delete", "test"], "", "typo"),
        (
            vec!["note", "create", "--file", "-"],
            r#"{"exercise_template_id":"example","content":"text"}"#,
            "result.typo",
        ),
        (
            vec!["workout", "image", "test", "--file", "-"],
            "RIFF1234WEBP",
            "result.mdeia",
        ),
        (
            vec!["measurement", "image", "2026-01-01", "--file", "-"],
            "RIFF1234WEBP",
            "result.picutre_url",
        ),
        (
            vec!["measurement", "update", "2026-01-01", "--file", "-"],
            r#"{"waist":12}"#,
            "changedFieds",
        ),
    ] {
        args.extend(["--fields", field, "--confirm", "--json"]);
        assert_eq!(cli.run_with_stdin(&args, input).code, 2);
    }
    assert!(mock.requests().is_empty());
}

#[test]
fn valid_projection_survives_missing_optional_response_fields() {
    let mock = Mock::start(|_| Reply::json(201, &json!({"id":"example"})));
    let out = Cli::against(&mock).run_with_stdin(
        &[
            "note",
            "create",
            "--file",
            "-",
            "--confirm",
            "--fields",
            "status,result.id,result.created_at",
            "--json",
        ],
        r#"{"exercise_template_id":"example","content":"text"}"#,
    );
    assert_eq!(out.code, 0);
    assert_eq!(
        out.json(),
        json!({"status":"success","result":{"id":"example","created_at":null}})
    );
    assert_eq!(mock.requests().len(), 1);
}

#[test]
fn all_search_groups_survive_compact_projection() {
    let mock = Mock::start(|_| {
        Reply::json(
            200,
            &json!({"page":1,"page_count":1,"exercise_templates":[{"title":"Example"}]}),
        )
    });
    let mut args = vec!["exercise", "search", "--fields", "title", "--json"];
    args.extend(["Example"; 50]);
    args.push("last");
    let out = Cli::against(&mock).run(&args).json();
    assert_eq!(out["queries"].as_array().unwrap().len(), 51);
    assert_eq!(out["queries"][50]["query"], "last");
    assert_eq!(mock.requests().len(), 1);
}

#[test]
fn search_skips_untitled_templates() {
    let mock = Mock::start(|_| {
        Reply::json(
            200,
            &json!({"page":1,"page_count":1,"exercise_templates":[{"id":"unknown"},{"title":null},{"title":"Example"}]}),
        )
    });
    let out = Cli::against(&mock)
        .run(&["exercise", "search", "example", "--json"])
        .json();
    assert_eq!(out["scanned"], 3);
    assert_eq!(out["queries"][0]["results"][0]["title"], "Example");
}

#[test]
fn leading_dash_note_filter_round_trips() {
    let mock = Mock::start(|r| {
        Reply::json(
            200,
            &json!({"page":if r.target.contains("page=2&"){2}else{1},"page_count":2,"pinned_notes":[]}),
        )
    });
    let cli = Cli::against(&mock);
    let page = cli
        .run(&["note", "list", "--exercise=-test", "--json"])
        .json();
    let args = page["help"][0]
        .as_str()
        .unwrap()
        .split_whitespace()
        .skip(1)
        .collect::<Vec<_>>();
    assert_eq!(cli.run(&args).code, 0);
    assert!(mock.targets()[1].ends_with("exercise_template_id=-test"));
}

#[test]
fn invalid_projection_cannot_change_stored_credentials() {
    let cli = Cli::new().without_key();
    let path = cli.home().join(".config/hevy-axi/credentials.env");
    let out = cli.run_with_stdin(
        &["setup", "key", "--confirm", "--fields", "typo"],
        "test-value",
    );
    assert_eq!(out.code, 2);
    assert!(!path.exists());
    cli.stored_credentials("HEVY_API_KEY=test-value\n", 0o600);
    assert_eq!(
        cli.run(&["setup", "remove-key", "--confirm", "--fields", "typo"])
            .code,
        2
    );
    assert!(path.exists());
}

#[test]
fn nested_write_fields_follow_response_arrays_and_references() {
    let mock = Mock::start(|_| {
        Reply::json(
            201,
            &json!({"media":[{"url":"sample","type":"image"},{"type":"image"}]}),
        )
    });
    let cli = Cli::against(&mock);
    let upload = |fields: &str| {
        cli.run_with_stdin(
            &[
                "workout",
                "image",
                "test",
                "--file",
                "-",
                "--confirm",
                "--fields",
                fields,
                "--json",
            ],
            "RIFF1234WEBP",
        )
    };
    assert_eq!(upload("result.media.typo").code, 2);
    assert!(mock.requests().is_empty());
    let out = upload("status,result.media.url");
    assert_eq!(out.code, 0);
    assert_eq!(
        out.json(),
        json!({"status":"success","result":{"media":[{"url":"sample"},{"url":null}]}})
    );
    assert_eq!(mock.requests().len(), 1);
}
