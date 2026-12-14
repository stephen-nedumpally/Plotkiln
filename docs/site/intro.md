# Plotkiln documentation

Plotkiln turns Plotly figure JSON into SVG, PNG and PDF without a browser.
It is a Rust library and command-line tool, built to replace Kaleido's
headless Chrome for static export: one small binary, fast cold start, low
memory, and output that matches plotly.js closely.

**Status: development is paused after phase 4 of a planned 12.** The
code, benchmarks and docs are complete for what was built; no further
phase is planned. [Planned vs built](../plan/STATUS.md) says what was
built and what a future maintainer would look at first.

These pages are generated from the Markdown in the repository by
`docs/site/build.py`, so the files and the site never disagree. Every page
says which file it came from.

## Start here

| If you want to | Read |
|---|---|
| work on the code as an agent or a new contributor | the agent guide below (it is `AGENTS.md`) |
| understand how a figure becomes an image | [Architecture](../ARCHITECTURE.md) |
| call the CLI or parse its reports | [CLI reference](../api/cli.json) |
| see what each phase planned and what was built | [Planned vs built](../plan/STATUS.md) |
| see what reviewers found and how it was fixed | [Reviews](../reviews/phase-04.md) |
| check speed, memory and accuracy against Kaleido | [Benchmarks](../BENCHMARKS.md) |
| know what is still wrong before you "fix" it | [Known issues](../KNOWN_ISSUES.md) |
| see what changed, release by release | [Changelog](../../CHANGELOG.md) |

## Interfaces at a glance

| Interface | Status |
|---|---|
| CLI: `plotkiln render`, `plotkiln batch`, `plotkiln info` | built (phase 1); `--route`, `--png-compression`, `--engine-recycle-mb`, `plotkiln inspect` added in phase 2 |
| Rust library: `plotkiln::Renderer` | built (phase 1); native route for scatter in phase 2, bar, dates, categories and `auto` in phase 3, histogram, box, log axes and colour scales in phase 4 |
| Python package, MCP server, HTTP service | not built; not planned, development is paused after phase 4 |
