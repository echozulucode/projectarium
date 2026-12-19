# Projectarium: independent UI/UX and productivity review

**Date:** 2026-12-18
**Baseline:** `main` at ce2cc15. Desktop debug build, Windows 11 (build 26300), 1366×768, 1280×800 and 1920×1080 viewports.
**Status:** Proposal for discussion. Nothing in this folder changes production code, feature files or the plan, and nothing here has been approved for implementation.

| # | Document | What it answers |
|---|---|---|
| 01 | [Executive summary](01-executive-summary.md) | Overall verdict, the ten most important problems, what to remove, the recommended direction |
| 02 | [Current experience audit](02-current-experience-audit.md) | Annotated screenshots, findings by screen and workflow, measured interaction costs |
| 03 | [Proposed experience](03-proposed-experience.md) | Layout, navigation, the Clean, Archive and Remove flows, observations, dialogs and microcopy |
| 04 | [Safety and friction matrix](04-safety-friction-matrix.md) | Risk, evidence, defaults, confirmation and recovery for every consequential operation, including quarantine, the Recycle Bin and Git |
| 05 | [Revised acceptance criteria](05-revised-acceptance-criteria.md) | Keep/Simplify/Replace/Remove classification of the existing scenarios, plus proposed Gherkin |
| 06 | [Prioritized implementation plan](06-implementation-plan.md) | Work packages PA-8.1 to PA-8.9 with acceptance and verification, plus before-and-after costs |
| 07 | [PA-8.1 work package](07-work-package-pa-8.1.md) | Detailed plan for the first package, plus the revised PA-8.3 that keeps Squeaky Clean as a deeper scope |

`screenshots/` holds the captures referenced throughout. Every capture comes from the running app with a disposable synthetic catalog. The fixture path prefix was replaced with `D:\Dev` before capture.

## How the review was done

1. I read AGENTS.md, README.md, the plan, status, contract, detections, the issue and lesson registers and all 27 feature files.
2. Five independent reviewers each wrote findings without seeing the others':
   - visual design and information architecture
   - workflow efficiency and cognitive load
   - cleanup, archive and removal usability
   - safety requirements versus unnecessary restrictions
   - feature files and acceptance criteria

   Their findings are merged here. Where they disagreed, the disagreement is called out.
3. I built a synthetic catalog of 37 projects under a new temporary folder with an isolated `PROJECTARIUM_HOME` and WebView2 profile. It contained:
   - committed Rust, Python and npm projects
   - an uncommitted prototype (named `hexconvert` after the real example)
   - a non-Git folder project
   - ignored scratch, log and `.env` files
   - twelve old projects
   - two duplicate groups (five clones and two clones)
4. I launched the app with `just dev` and drove the real WebView2 UI over the DevTools protocol.
   - Vite port 1420 was already in use by an existing dev server, so the recipe's Vite step failed.
   - Tauri still launched the desktop against that server, from the same checkout, with the isolated catalog.
   - The user's own running instance and catalog were not touched.
5. I ran these on fixtures only:
   - one single-project cleanup
   - a 35-project batch cleanup
   - an archive and restore
   - a keeper designation
   - a whole-checkout quarantine

Measurements marked **observed** come from those runs. Measurements marked **traced** come from reading the code. Measurements marked **predicted** are estimates for the proposed design.

No real project was scanned, cleaned, archived or removed. No existing quarantine or archive data was modified. Nothing was committed or pushed.
