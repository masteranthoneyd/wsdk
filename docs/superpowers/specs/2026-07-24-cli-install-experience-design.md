# wsdk CLI Install Experience Design

**Date:** 2026-07-24

## Goal

Improve the Java CLI workflow by making `list` output directly actionable and aligned, and by making long-running `install` operations visibly progress without changing the existing `use` semantics.

## Scope

- Replace the current `Distribution / Java / Resolved version / Status` list with `Selector / Version / Status`.
- Align list columns from the actual display width of all headers and values.
- Show download progress for `wsdk install java <selector>`.
- Show short messages for resolving metadata, checksum verification, and archive extraction.
- Preserve the rule that `wsdk use` only selects an already-installed, healthy JDK.
- Preserve all existing package selection, integrity, rollback, and exit-code behavior.

New command flags, automatic installation from `use`, colors, and unrelated lifecycle changes are outside this scope.

## List Output

`wsdk list java` prints three columns:

```text
Selector                 Version      Status
corretto-17              17.0.16+8    available
graalvm-community-21     21.0.8+9     installed
temurin-21               21.0.8+9     installed, default
```

The selector is the exact value accepted by `install`, `use`, `default`, and `uninstall`. Public CLI help and documentation consistently call this value a selector, matching the existing domain type.

Rows are sorted lexically by selector for predictable scanning and snapshot testing. The renderer computes each non-final column width from its header and all rendered values, then inserts two spaces between columns. It must not rely on fixed hard-coded widths.

The existing status values remain `available`, `installed`, and `installed, default`. When metadata falls back to the cache, the cache notice is diagnostic output and is written to stderr after the table.

## Install Progress

An interactive installation resembles:

```text
Resolving temurin-21...
Downloading  [##############------] 72%  142.3 MiB / 197.6 MiB  18.4 MiB/s  ETA 3s
Verifying checksum...
Extracting...
Installed Java temurin-21 (21.0.8+9).
```

Only the download is a dynamic progress bar. Resolving, verification, and extraction are stable phase messages. Progress and phase messages go to stderr; the final success result remains on stdout.

When the HTTP response has a content length, the progress bar shows downloaded bytes, total bytes, percentage, transfer speed, and ETA. When the length is unknown, it shows a spinner and downloaded bytes without inventing a percentage or ETA.

When stderr is not an interactive terminal, the renderer emits stable phase lines without carriage-return updates or ANSI control sequences. This keeps redirected output and CI logs readable. The terminal renderer rate-limits redraws; the downloader reports byte progress without embedding timing or terminal policy.

If the selector is already installed, installation retains its existing short-circuit behavior: no download, checksum, or extraction phase is displayed, and the existing `already installed` result is printed.

## Architecture

The application layer defines an installation progress observer with events for download start, downloaded-byte updates, verification, extraction, and completion. A no-op observer supports callers that do not need presentation. `InstallService` owns those event transitions because it owns that part of the installation workflow. The CLI emits the resolving phase before it loads metadata, since metadata resolution occurs before `InstallService` is invoked.

The downloader accepts a byte-progress callback. `HttpDownloader` reads the response in chunks, writes each chunk to the partial archive, and reports cumulative bytes together with the optional content length. It retains HTTPS enforcement, timeout behavior, length validation, and error redaction.

The CLI owns the concrete renderer. It detects whether stderr is a terminal, renders the interactive progress bar when appropriate, and otherwise emits plain phase lines. Neither the domain model nor HTTP infrastructure contains user-facing terminal text.

The CLI entry boundary accepts stdout and stderr separately so tests can assert that final results and diagnostics remain isolated. The PowerShell wrapper continues to consume stdout JSON only for `use` and `default`; `install` remains a normal native invocation and displays stderr progress directly.

## Error Handling

Before propagating any download, checksum, archive, access, or metadata error, the renderer clears or finishes the active progress line so the existing error is printed on a clean line. Existing error categories and exit codes remain unchanged.

Partial downloads and staging directories retain the existing cleanup behavior. A progress observer failure must never weaken archive verification, state consistency, or rollback. Rendering is therefore best-effort; installation correctness does not depend on successfully drawing terminal output.

## Testing

Implementation follows test-driven development and covers:

- Three-column list headings and removal of the redundant distribution and Java columns.
- Correct alignment with short and long selectors and version strings.
- Lexical selector ordering and unchanged status values.
- Installation event order for a new installation.
- No download-related events for an already-installed selector.
- Known-length and unknown-length byte progress.
- Plain non-interactive output without ANSI escapes or carriage-return redraws.
- Clean error output after download, checksum, and extraction failures.
- Separation of stdout results from stderr progress and cached-metadata notices.
- Existing PowerShell environment-delta behavior.

The final verification set is:

```powershell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
powershell -NoProfile -ExecutionPolicy Bypass -File tests\powershell\Run-Tests.ps1
```
