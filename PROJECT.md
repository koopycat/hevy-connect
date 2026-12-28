---
status: experiment
created: 2026-10-07
review_after: 2027-01-05
---

# hevy-connect

## Intent

Determine whether Hevy's early Public API is sufficient for safe, agent-ergonomic access to training data and supported writes. Capture the full documented contract, compare it with live behavior, and implement an AXI CLI without implying access to undocumented AI Trainer plans.

## Outcome

- Completed a deep analysis of the official OpenAPI contract: 18 paths, 28 operations, authentication, pagination, mutation semantics, inconsistencies, and API risks are recorded in `docs/hevy-api-analysis.md`.
- Built `hevy-axi`, a full CLI for all 28 operations (first in TypeScript, then ported to a single native Rust binary for easier distribution, verified byte-identical against the original on 280 scenarios), with compact TOON output, JSON and field projection, bounded pagination, structured errors, secure credential resolution, and explicit mutation confirmation and dry runs.
- The CLI searches live exercise titles across pages, manages pinned notes, and uploads workout images and measurement pictures.
- Native statistics cover set rows, session progression, records, weekly volume and primary muscle groups. Workout and routine exports prepare JSON bodies for offline review. These commands replace the general skill’s two scripts.
- Safety behavior includes no POST/PUT/DELETE retries, full-state handling for replacement writes, read-merge-write measurement updates, credential redaction, and no response or health-data cache.
- Validation is comprehensive and currently passes `just check`; use that canonical command rather than relying on a fixed test count.
- Observed live deviations are handled defensively: workout events requested without `since` can arrive under a `workouts` envelope, and routine folders can arrive under the legacy `routines` envelope instead of documented keys.
- The Public API does not document an operation for Hevy's AI Trainer; its plans must not be presented as available through this CLI.

## Decision

- [ ] Keep or promote
- [ ] Trash after review
- [ ] Keep as reference
