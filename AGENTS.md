# hevy-axi agent guide

`hevy-axi` is an agent-ergonomic CLI over all 28 documented Hevy Public API operations, shipped as one native Rust binary. Keep the interface safe for unattended reads and deliberately gated mutations.

## Commands

```bash
devenv shell -- just --list
devenv shell -- just check
```

`just check` is the only gate: format, Clippy with warnings denied, all tests, release build. Tests run the real binary against a local mock server; never call the real Hevy API from a test. `just api-sync` and `just api-sync-check` need the network and stay out of `check`. Build binaries you distribute (`just install`, releases) outside `devenv shell`: inside it, macOS binaries link a `/nix/store` libiconv that other machines lack.

## Releases

Bump `version` in `Cargo.toml` (the lockfile follows), merge to `main`, then tag that commit `vX.Y.Z` and push the tag. `release.yml` refuses a tag whose core version differs from `Cargo.toml`, runs `just check`, builds archives for macOS arm64, Linux arm64, and Linux amd64, publishes the GitHub release with `checksums.txt`, and writes `Formula/hevy-axi.rb` in `koopycat/homebrew-tap` through the `HOMEBREW_APP_CLIENT_ID` and `HOMEBREW_APP_PRIVATE_KEY` secrets. Use the GitHub App's Client ID, not its numeric App ID. A tag with a prerelease suffix (`v0.2.0-rc.1`) publishes a prerelease and leaves the tap alone. The binary's `--version` output is the bare version and the formula test asserts it.

## Skill

`skills/hevy-add-exercise` is the only copy of the agent skill that drives this CLI; change it here, together with any CLI behavior it relies on. `~/src/inkubator/my_agents/skills/hevy-add-exercise` is a symlink to it, and `.agents-skills.toml` selects it for this project. `my_agents/bin/agents-sync` creates the ignored links in `.claude/skills/`, `.agents/skills/` and `.pi/skills/`; never copy the skill elsewhere.

## Invariants

- Never commit or print API keys, real Hevy IDs, or personal health/workout data; credential files remain local and mode `0600`. The CLI reads the key only from `HEVY_API_KEY` or the stored `~/.config/hevy-axi/credentials.env`, and the base URL only from `HEVY_API_BASE_URL`; never add a project `.env` or other file source. Gitleaks (`.gitleaks.toml`, pre-commit hooks, `.github/workflows/security.yml`) scans every commit; a finding is fixed, never allowlisted to get past it.
- Never add response, health-data, or synchronization caches. Commands read live state and redact credentials from failures.
- Never add Node, pnpm, TypeScript, or other runtime dependencies: the binary stays self-contained. This repository contains no JavaScript. macOS and Linux only.
- Treat the Hevy API as unstable: responses are read as plain JSON with tolerant envelope handling, not rigid types. Re-check the official contract before release; see `docs/hevy-api-analysis.md`.
- `docs/hevy-openapi.json` is the verbatim official OpenAPI document from `https://developers.hevy.com/openapi.json`, captured 2026-12-27. Never edit it by hand; replace it only with `just api-sync`. Unit tests in `resource/tests.rs`, `compact/tests.rs` and `mutate/tests.rs` compare the hand-written tables with it, so a contract change fails `just check` until a person has reviewed those tables. After a sync that changes content, update the capture date here and the date and SHA-256 (`shasum -a 256 docs/hevy-openapi.json`) in `docs/hevy-api-analysis.md`, and the analysis wherever the contract changed. The weekly workflow `.github/workflows/api-sync.yml` only runs `just api-sync-check` with a read-only token; a failed run is the signal to sync locally. It never commits, pushes, or opens pull requests.
- Unit tests live in a sibling `<module>/tests.rs` declared as `#[cfg(test)] mod tests;`, not inline in the module source; `tests/` holds the integration suite.
- Keep POST, PUT and DELETE free of automatic retries. Mutations require explicit `--confirm` or offline `--dry-run`; measurement update must retain its read-merge-write protection. `exercise create` checks every template title on `--confirm` (never on `--dry-run`) and refuses a match unless `--allow-duplicate` is given; if that scan cannot complete, nothing is created.
- Never write to stderr. Results and errors are TOON or JSON on stdout; exit codes are 0, 1 (runtime failure) and 2 (usage or unsafe local configuration). Field names, error codes and exit codes are a contract for agents.
- Dependency updates come from Renovate through the shared preset `github>koopycat/renovate-config` (`renovate.json`): one weekly PR for minor and patch updates, GitHub Actions in their own PR pinned to commit SHAs with a version comment (keep the version as the last text of the comment), majors only when ticked on the Dependency Dashboard. Do not add Dependabot version or security updates; the two bots would open the same PR.
- Keep `PROJECT.md` outcome and unchecked experiment decision current when a change alters the tested hypothesis or lifecycle.
