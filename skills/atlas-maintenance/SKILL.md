---
name: atlas-maintenance
description: Use when maintaining a Nyades Atlas Markdown vault, recording or correcting project requests, evidence, work, blockers, statuses, or migrating cards between folders while preserving links and history.
---

# Atlas maintenance

**Principle:** record what really happened, at the correct scope. The Markdown cards and explicit graph edges are the source of truth; generated indexes are not an editable task database.

## Before editing

1. Identify the user-authorized vault root. Read its README and AGENTS guidance, inspect appropriate `Graph/project-tracker.json` project chain and canonical Markdown. Do not read excluded private folders or secrets.
2. Locate stable canonical ID, path, last sequence, registration time, current blockers, and last owner request separately. Do not infer a resolved state from a green card for an unrelated test.
3. Choose the next scoped card and its outcome; if an unrelated success leaves a hard blocker, prepare the paired evidence and remaining-gate cards together. A claim without reproducible proof is `reported-done`, not `verified`. A user request/correction is not the same as a completed task.

## Record a stage

- New project: one root in `Notes/<slug>/track-<slug>.md`, group `project-<slug>`, type project, sequence 0000. All stages use this same folder/group. Keep canonical ID stable even when paths later move.
- Existing project: append `track-<slug>-NNN-<type>.md`, next contiguous sequence, actual UTC registration time (do not backdate), exact originating message or evidence metadata only when authorized, scope and remaining uncertainty. Copy existing frontmatter shape and use valid kind.
- Required tags: tracker, tracker/project/<slug>, tracker/type/<type>, tracker/status/<status>, tracker/date/YYYY-MM-DD, tracker/seq/NNNN, tracker/at/YYYY-MM-DDTHH:MM:SSZ. Add tracker/user-request for actual owner requests/corrections. For assignment only, confirmed tracker/owner/<slug>.
- Add canonical ID link from previous stage in Graph/edges.json. Update current project root summary (do not erase previous evidence) and any existing overview link.
- On an existing layout, reserve/append the new position with `python tools/project_layout.py --vault <root> append <id>`. If a slot is absent/full, perform explicit reflow after reviewing manual positions; never stack overlapping cards or silently discard layout.
- Run `python tools/atlas.py --vault <root> validate`, then `python tools/atlas.py --vault <root> build`. Verify the new current card and edge, unchanged historical event prefix, and exact project state. Re-run only failed/new scope, not unrelated successful QA.

## Status decision

| Observed state | Card type / status |
| --- | --- |
| Owner asks or corrects | request / requested; owner tag |
| Work underway | work / active |
| Specific obstacle | blocker / blocked |
| Need real next action or confirmation | next / waiting |
| Claimed done without evidence | evidence / reported-done |
| Exact scoped artifact/test confirmed | evidence / verified |
| Planning or historical fact | decision / recorded |

**Open blockers survive unrelated successes.** The current tracker is chronological, not a proof engine. If an unrelated evidence card passes while a package is still blocked, record verified evidence for that scope and append a next/blocked (or blocker/blocked) stage explicitly naming the hard remaining package gate. Use next/waiting only when it is genuinely an ordinary pending action rather than a stop. Write both cards and their links before one validate/build/index publication; do not expose the transient unrelated green stage as the current project state. Never label the whole project released, accepted, or uploaded merely because local tests pass.

**Gray obsolete blockers:** do not modify old note status, timestamp or history. Append a later same-project non-user evidence/decision/work/next card with `tracker/supersedes-<old-canonical-id>` and a reason/proof specifically resolving that obstacle. A new open gate is not an obsolete gate by age. No blanket superseding.

## Move cards without losing history

1. Back up canonical files and graph metadata. Read existing source/target paths and check for collisions; use rename, never recreate with a new ID.
2. Move to the physical project directory, update current layout position keys and current relative file references; keep canonical ID edges and Wiki links stable. Review all old path occurrences. Historical event note_path remains unchanged.
3. Validate/build; compare existing ID set, edge set, authored source text, and byte-exact event history prefix. Generated backlink footers may legitimately change; authored status/content and prior events must not. Ensure one canvas still displays all project collections. Inspect version-controlled rename/diff. Stop if an old record was rewritten.

## Evidence checklist

Current card says: action, exact version/scope, actual test/receipt or artifact (path/checksum when useful), outcome, outstanding gate, next responsible action. Distinguish local source, installed build, CI publication, physical headset test and owner acceptance. Do not claim a later stage without corresponding evidence. Use synthetic examples in public docs. Never copy credentials, raw private notes, chat IDs, private paths or screenshots into a public repository. Remote publication is a separate explicit owner action.

For implementation details see [vault format](../../docs/vault-format.md). The fictional demo can be generated with `python tools/create_demo.py --destination <new-folder>`; `python -m unittest discover -s tools -p "test_*.py"` exercises nested moves, tracker integrity, layout and history preservation.
