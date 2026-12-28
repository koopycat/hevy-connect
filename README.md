# hevy-axi

`hevy-axi` is a single-binary CLI for all 28 operations in the Hevy Public API. It gives shell agents and humans compact, deterministic access to workouts, routines, exercise templates and history, routine folders, pinned notes, body measurements, and account metadata.

The interface follows the [AXI principles](https://axi.md/): minimize schema and token overhead, return structured errors and explicit empty states, and include useful next commands. Output is [TOON](https://toonformat.dev/) by default because AXI recommends it as a token-efficient alternative to JSON; JSON remains available for conventional tooling.

## API status

The CLI uses the [Hevy Public API](https://developers.hevy.com/docs) with a personal API key from [Hevy developer settings](https://developers.hevy.com/api-key). Personal keys require **Hevy Pro**. The CLI tolerates a few known response variations, but it cannot make this experimental API stable.

## Install and run

`hevy-axi` is one self-contained native binary (macOS and Linux, about 2 MB) with no runtime to install. Prebuilt releases are available for Apple Silicon macOS and for Linux on arm64 and amd64. To install with Homebrew:

```bash
brew install koopycat/tap/hevy-axi
hevy-axi --version
```

Or build it from a checkout with a Rust toolchain (1.96 or newer) and [`just`](https://just.systems):

```bash
just install          # builds target/release/hevy-axi and copies it to ~/.local/bin
hevy-axi --version
```

Or run it from source while developing:

```bash
just run --help
just run workout count
```

Releases are built by `.github/workflows/release.yml` (see AGENTS.md). To build a binary by hand, use `just build` and copy `target/release/hevy-axi`. Build it outside `devenv shell`: inside it, macOS binaries link a library from `/nix/store` that other machines lack. Outside it, the binary depends only on system libraries; TLS is built in (rustls), so no OpenSSL is needed.

## Secure API-key setup

Never put a key on the command line. The CLI reads the key from one of two sources, in precedence order:

1. `HEVY_API_KEY` in the process environment.
2. `~/.config/hevy-axi/credentials.env`, written by `setup key`.

A project `.env` is never read. For global storage, read the key without echoing it and send it over stdin:

```bash
read -rsp "Hevy API key: " HEVY_API_KEY; printf '\n'
printf '%s\n' "$HEVY_API_KEY" | hevy-axi setup key --confirm
unset HEVY_API_KEY
hevy-axi setup status
```

For one process, export `HEVY_API_KEY` through your shell or secret manager.

The stored file must be a regular file (never a symlink) owned by you with no group or world permissions (mode `0600`); otherwise the CLI refuses it. Setup secures the directory as `0700`, writes the file atomically as `0600`, and never returns the key. `setup remove-key --confirm` removes only the stored file, not an environment key.

## Commands and API coverage

Every command supports `--help`. The table includes all 28 documented operations and the local commands.

| Resource      | Actions                                                                                      | API operations                                       |
| ------------- | -------------------------------------------------------------------------------------------- | ---------------------------------------------------- |
| `user`        | `info`                                                                                       | `GET /v1/user/info`                                  |
| `workout`     | `list`, `create`, `count`, `events`, `view <id>`, `update <id>`, `image <id>`, `export <id>` | 7 workout operations                                 |
| `routine`     | `list`, `create`, `view <id>`, `update <id>`, `export <id>`                                  | 4 routine operations                                 |
| `exercise`    | `list`, `create`, `view <id>`, `history <id>`, `search <query>...`                           | 3 exercise-template operations plus exercise history |
| `folder`      | `list`, `create`, `view <id>`                                                                | 3 routine-folder operations                          |
| `measurement` | `list`, `create`, `view <YYYY-MM-DD>`, `update <YYYY-MM-DD>`, `image <YYYY-MM-DD>`           | 5 body-measurement operations                        |
| `note`        | `list`, `create`, `update <id>`, `delete <id>`                                               | 4 pinned-note operations                             |
| `stats`       | `rows`, `sessions`, `summary`, `weekly`, `muscles`                                           | Local calculations over live reads or JSON input     |
| `setup`       | `status`, `key`, `remove-key`                                                                | Local credential setup; no Hevy API operation        |

Running `hevy-axi` with no arguments shows the home view: whether a key is configured, its credential source, and next commands. It makes no API call and shows no account or workout data, so it is safe to run at the start of every agent session.

## Output, fields, and pagination

- TOON is the default. Use `--json` or `--format json` for JSON.
- Default views normalize inconsistent Hevy envelopes and select compact fields. `--fields id,title` projects comma-separated paths from that compact output.
- `--full` returns the untruncated wire-oriented payload and cannot be combined with `--fields`.
- `workout view` and `routine view` list each exercise's sets (type, weight, reps, distance, duration, and custom metric) without `--full`. Workout sets add RPE; routine sets add the planned rep range as `repRangeStart` and `repRangeEnd`.
- Long strings are truncated explicitly in compact output; use `--full` to bypass truncation.
- Lists accept `--page`, `--page-size`, `--limit`, and `--all`. `--all` starts at page 1 and cannot be combined with `--page`.
- When `--limit` stops inside a page, `hasMore` is true and `resume: {page, skip}` names that page and how many of its leading items were already returned; the continuation command re-reads that page. `totalCount` appears only when it is exact.
- API page sizes are at most 10 except exercise templates and pinned notes, which allow 100. Automatic pagination is capped at 500 pages and 5,000 items.
- Workout events accept `--since <ISO-8601>`. If omitted, the CLI still sends the Unix epoch explicitly.
- Exercise history is not paginated; constrain it with `--start` and `--end` when possible.

## Statistics

```bash
hevy-axi stats weekly --since 2026-01-01 --until 2026-03-31
hevy-axi stats summary --fields exerciseTitle,heaviestSet,bestE1rmKg
hevy-axi stats sessions --template "$template_id"
hevy-axi stats muscles --json
hevy-axi stats rows --limit 20
hevy-axi exercise history "$template_id" --full --json | hevy-axi stats summary --file -
```

All modes read workout pages live unless you supply `--file <path|->`. The usual 500-page and 5,000-item safety limits apply. Date and template filters run locally. `--limit` limits the report after calculation. Rows and sessions are chronological. Summary sorts by number of sessions, then title. The default format is TOON. Use `--json` for the report object with a `results` array and camelCase columns. The former skill's CSV output is not part of the CLI.

- `rows` includes warm-ups. Aggregates use working sets. Weekly workout time counts each workout once, including warm-ups.
- Volume is the sum of kilograms × repetitions where both are available. No bodyweight or assistance adjustment is inferred. The heaviest set uses reps to break ties. Estimated 1RM uses Epley for 2–12 reps with positive weight and the actual load for one rep.
- Days and ISO weeks follow the local time zone at workout start. Both day bounds are inclusive. Set `TZ=UTC` for UTC reports.
- `muscles` assigns each exercise to its primary muscle only. Unmatched templates appear under `unknown`. Pass `--templates <path>` with exercise list JSON containing IDs and primary muscles to supply the lookup yourself. This is required for offline muscle reports.
- Offline input accepts a full workout view, workout list, workout array, events or exercise history. Only supplied entries are counted. Events describe changes and can include multiple versions of one session. Use a complete workout list for lifetime records. Each input is limited to 64 MiB. No response files are created.

## Preparing workout and routine edits

```bash
hevy-axi workout export "$workout_id" --private yes | hevy-axi workout update "$workout_id" --file - --dry-run --full
hevy-axi routine export "$routine_id" --notes "$existing_notes" | hevy-axi routine update "$routine_id" --file - --dry-run --full
```

Export reads one record and prints an untruncated JSON write body. To work offline, replace the ID with `--file <path|->` containing a `view --full --json` response. Keep temporary files private and remove them after use. Export omits read-only metadata and keeps set order, supersets, exercise note order, planned rep ranges and workout RPE where applicable. When Hevy omits privacy or routine notes, verify the intended value before choosing `--private yes|no`, `--notes <text>` or `--clear-notes`. Clearing sets routine notes to null. To seed a new routine from a workout, pass the full workout JSON to `routine export --file - --notes <text>`. This drops RPE. Review the folder and rest times before creating the routine.

Edit the exported body, inspect the preview, then confirm the authorized change once and read back the record. A dry run cannot check remote IDs or concurrent changes. No separate general Hevy skill or Node runtime is required.

## Search, notes and images

```bash
hevy-axi exercise search "Incline Press" "Cable Row" --limit 5 --json
hevy-axi note list --exercise "$template_id" --all
hevy-axi note create --file note.json --dry-run
hevy-axi note update "$note_id" --file edit.json --dry-run
hevy-axi note delete "$note_id" --dry-run
hevy-axi workout image "$workout_id" --file photo.jpg --dry-run
hevy-axi measurement image 2026-01-01 --file progress.png --dry-run
```

Search reads all template pages once per invocation and ranks each query locally. Templates without a usable title count toward `scanned` and are skipped during matching. Compact output preserves a group for every query, including empty groups. Exact matches come first, followed by prefixes, substrings, unordered fragments and ordered character matches. Each group in `queries` reports `resultCount`, `totalCount` and `hasMore`. Increase `--limit` to see more than 10 matches per query.

For note creation use `{"exercise_template_id":"<template-id>","content":"<text>"}`. For updates supply only `{"content":"<text>"}`. Both accept an optional `pinned_note` envelope and up to 10,000 characters of nonblank content. These notes belong to exercise templates. Workout and routine exercises have separate `pinned_notes` arrays. Inspect them with `--full` before updating. An empty array on update removes the exercise's notes.

Image commands accept raw JPEG, PNG or WebP from a regular file or stdin. The CLI checks the signature and limits input to 10 MiB. Hevy validates decoding and enforces 10 MB and 50 megapixels. Workout images append to a maximum of three media items. A measurement upload replaces the picture on an existing date. Use `--full` on reads to inspect `media` and `picture_url`. Replace `--dry-run` with `--confirm` to send a change.

## Examples

Read compact data and select only needed fields:

```bash
hevy-axi workout count
hevy-axi workout list --page-size 10 --fields id,title,startTime
hevy-axi exercise list --all --limit 200 --json
hevy-axi workout events --since 2024-01-01T00:00:00Z
```

Preview a mutation without loading credentials or contacting Hevy:

```bash
payload="$(mktemp)"
printf '%s\n' '{"title":"CLI test folder"}' > "$payload"
hevy-axi folder create --file "$payload" --dry-run --full
rm -f "$payload"
```

To execute the same mutation, inspect the preview first and then opt in explicitly. Folder creation inserts at index 0 and reorders existing folders.

```bash
payload="$(mktemp)"
printf '%s\n' '{"title":"CLI test folder"}' > "$payload"
hevy-axi folder create --file "$payload" --dry-run
hevy-axi folder create --file "$payload" --confirm
rm -f "$payload"
```

JSON mutation input may also come from stdin with `--file -`. It must be a JSON object no larger than 1 MiB; regular files must not be symlinks. The CLI accepts either a bare resource object or the documented envelope where applicable.

## Mutation and retry safety

- Confirmed writes validate `--fields` before making requests or changing stored credentials. Select documented response paths such as `status,result.media.url` or request `result` for the whole server response. Missing optional fields project to `null`.
- Every POST or PUT requires `--file` and exactly one of `--dry-run` or `--confirm`. There are no prompts and no implicit writes.
- POST creates are non-idempotent and are **never retried**. If a response is lost, inspect Hevy before trying again; a retry may create a duplicate.
- PUT requests are also **never retried**. The CLI requires complete intended state for workout and routine updates, not because Hevy documents replacement behavior (it does not), but to avoid ambiguous partial writes. Workout updates must explicitly include `is_private`: the API gives it a default of `false`, and omitting it could change a private workout. The workout read response does not include this setting, so check its value in Hevy before updating. Hevy offers no revisions or conditional writes.
- Hevy defines measurement PUT as full replacement, where omitted values become null. The CLI protects partial updates by reading the existing date, merging supplied fields, and sending the resulting complete measurement; an explicit `null` clears a metric. Concurrent external edits can still be overwritten.
- Folder creation changes folder order by inserting the new folder first.
- A confirmed `exercise create` reports the new template's ID as the string field `id`, read from whichever response shape Hevy sends, and a `help` command to read it back. If the response holds no usable ID, `id` is `null`; the template may still exist, so find it by title instead of creating it again.
- Only `note delete` supports DELETE. It requires exactly one of `--dry-run` and `--confirm` and takes no file.
- The CLI keeps no response, health, or synchronization cache. Live reads always fetch fresh data. Offline statistics, exports and dry runs need no credentials.
- GET requests alone may retry selected network, rate-limit, and transient gateway failures, at most twice. POST, PUT and DELETE never retry.

## Errors and exit codes

Results and errors are structured as TOON or JSON on stdout so callers can parse both paths. Error objects contain a stable `code`, safe message, optional redacted details, and suggestions. The API key is centrally redacted from upstream error bodies. HTTP failures append Hevy's `{error}` text to the message; network failures report only the system error code, such as `ECONNREFUSED`, as `details.cause`.

| Exit | Meaning                                                                                                                                                                                                     |
| ---: | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
|  `0` | Success, including a closed downstream pipe (`EPIPE`)                                                                                                                                                       |
|  `1` | Configuration, network, timeout, protocol, or API failure: `BAD_REQUEST` (400), `AUTH_ERROR` (401), `FORBIDDEN` (403, including account limits), `NOT_FOUND`, `CONFLICT` (409), `RATE_LIMITED`, `API_ERROR` |
|  `2` | Invalid command, flag, argument, input, or unsafe local configuration (`CONFIG_INSECURE`)                                                                                                                   |

Unknown commands and flags fail loudly. Requests time out after 20 seconds, successful bodies are bounded to 10 MiB, and error bodies to 8 KiB.

## Ambient agent context

To show agents whether Hevy is configured at the start of a session, run `hevy-axi` with no arguments from your own SessionStart hook. The home view makes no API call and contains only configuration status and next commands, never the API key, account, or workout data. `hevy-axi` does not install hooks itself.

## Configuration

| Setting             | Purpose                                                         |
| ------------------- | --------------------------------------------------------------- |
| `HEVY_API_KEY`      | Preferred process-level API key                                 |
| `HEVY_API_BASE_URL` | Explicit API origin override; default `https://api.hevyapp.com` |

`HEVY_API_BASE_URL` is never discovered from OpenAPI or a response. Set it only to an endpoint you explicitly trust, because the API key is sent there. It must be HTTPS, contain no user information, query, or fragment, and trailing slashes are removed. Plain HTTP is accepted only for loopback test servers. It is read only from the environment, never from a file, so no file can send the key elsewhere.

TLS certificates are checked against a built-in set of public roots, not the system trust store, so a TLS-intercepting corporate proxy is not supported. Proxy environment variables (`HTTPS_PROXY`, `ALL_PROXY`, ...) are ignored on purpose: the API key is only ever sent directly to the base URL.

## Development

```bash
just test
just build
just check
```

`just check` runs format verification, Clippy with warnings denied, all unit and integration tests, and a release build. Integration tests run the real binary against a local mock server, so they need no API key or network.

`just api-sync-check` compares the committed OpenAPI capture with Hevy's live docs (network), and `just api-sync` adopts a change.

## Limitations and observed live quirks

- Hevy publishes [rate limits](https://developers.hevy.com/rate-limits). The contract offers no idempotency keys or conditional writes.
- The documented events envelope is `events`, but a live request that omits `since` can return `workouts`. The CLI always sends an explicit default `since` and tolerates either envelope.
- The documented folder-list envelope is `routine_folders`, but live responses may use the legacy key `routines`; the CLI accepts both.
- The API has no documented operation for Hevy's AI Trainer. This CLI does not claim that Trainer plans are available.
- Exercise history has no documented page or maximum range. Large unbounded histories can produce large responses.
- No persistent cache or sync cursor is maintained. Use explicit timestamps and reconcile important state directly with Hevy.

For the contract inventory, schema inconsistencies, documented behavior, live deviations, and design decisions, see [`docs/hevy-api-analysis.md`](docs/hevy-api-analysis.md).
