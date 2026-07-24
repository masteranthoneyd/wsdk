# CLI Install Experience Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Produce an aligned, directly actionable Java selector list and visible, script-safe progress for JDK installations.

**Architecture:** Keep list rendering and terminal presentation in the CLI, expose workflow events from `InstallService`, and expose byte progress from `Downloader`. Use `indicatif` only for interactive stderr; plain stderr receives stable phase lines in redirected and test execution.

**Tech Stack:** Rust 1.85, clap, reqwest blocking, indicatif, assert_cmd, tempfile, PowerShell 5.1/7.

---

### Task 1: Actionable list rows and dynamic table layout

**Files:**
- Modify: `src/application/lifecycle.rs`
- Modify: `src/cli/mod.rs`
- Modify: `tests/lifecycle.rs`
- Test: `src/cli/mod.rs`

- [ ] **Step 1: Write failing lifecycle tests for selector ordering**

Update `list_combines_available_installed_and_default_status` to assert selectors directly and add reverse-ordered package input:

```rust
assert_eq!(rows[0].selector.to_string(), "microsoft-17");
assert_eq!(rows[0].status, ListStatus::Available);
assert_eq!(rows[1].selector.to_string(), "temurin-21");
assert_eq!(rows[1].status, ListStatus::InstalledDefault);
```

- [ ] **Step 2: Run the lifecycle test and verify RED**

Run: `cargo test --test lifecycle list_combines_available_installed_and_default_status`

Expected: compilation fails because `ListRow` has no `selector` field.

- [ ] **Step 3: Store and sort by selector**

Change `ListRow` to expose the directly actionable value:

```rust
pub struct ListRow {
    pub selector: Selector,
    pub resolved_version: JavaVersion,
    pub status: ListStatus,
}
```

Construct it from each package and sort with:

```rust
rows.sort_by(|left, right| left.selector.to_string().cmp(&right.selector.to_string()));
```

- [ ] **Step 4: Run the lifecycle test and verify GREEN**

Run: `cargo test --test lifecycle list_combines_available_installed_and_default_status`

Expected: PASS.

- [ ] **Step 5: Write failing unit tests for table rendering**

Add `#[cfg(test)]` tests in `src/cli/mod.rs` which call a new pure `render_list(&[ListRow]) -> String` function and assert:

```rust
assert_eq!(
    render_list(&rows),
    concat!(
        "Selector              Version    Status\n",
        "microsoft-17          17.0.12+7  available\n",
        "graalvm-community-21  21.0.8+9   installed, default\n",
    )
);
assert!(!render_list(&rows).contains("Distribution"));
assert!(!render_list(&rows).contains("Resolved version"));
```

- [ ] **Step 6: Run the rendering test and verify RED**

Run: `cargo test cli::tests::list_table_uses_dynamic_selector_and_version_widths`

Expected: compilation fails because `render_list` does not exist.

- [ ] **Step 7: Implement dynamic three-column rendering**

Render strings first, calculate `selector_width` and `version_width` from headers and values, then use exactly two spaces between fields:

```rust
struct RenderedRow {
    selector: String,
    version: String,
    status: &'static str,
}

let rendered = rows.iter().map(|row| RenderedRow {
    selector: row.selector.to_string(),
    version: row.resolved_version.to_string(),
    status: status_text(row.status),
}).collect::<Vec<_>>();
let selector_width = rendered.iter().map(|row| row.selector.len()).max().unwrap_or(0).max("Selector".len());
let version_width = rendered.iter().map(|row| row.version.len()).max().unwrap_or(0).max("Version".len());
writeln!(output, "{:<selector_width$}  {:<version_width$}  Status", "Selector", "Version").unwrap();
```

Use `render_list` from `Command::List` and send the cached-metadata notice to stderr.

- [ ] **Step 8: Run focused and full tests**

Run: `cargo test cli::tests::list_table_uses_dynamic_selector_and_version_widths`

Run: `cargo test --test lifecycle`

Expected: both PASS.

- [ ] **Step 9: Commit the list change**

```powershell
git add src/application/lifecycle.rs src/cli/mod.rs tests/lifecycle.rs
git commit -m "feat: make Java list output directly actionable"
```

### Task 2: Download byte-progress contract

**Files:**
- Modify: `src/application/install.rs`
- Modify: `src/infrastructure/download.rs`
- Modify: `tests/download.rs`
- Modify: `tests/install.rs`

- [ ] **Step 1: Write a failing downloader contract test**

Extend the downloader test surface with a local `DownloadProgress` recorder and assert that known total size and cumulative bytes are observed:

```rust
#[derive(Default)]
struct RecordingDownloadProgress(RefCell<Vec<(u64, Option<u64>)>>);

impl DownloadProgress for RecordingDownloadProgress {
    fn advanced(&self, downloaded: u64, total: Option<u64>) {
        self.0.borrow_mut().push((downloaded, total));
    }
}
```

Update `CopyDownloader` to invoke `progress.advanced(bytes.len() as u64, Some(bytes.len() as u64))`, then assert the final recorded tuple equals the archive size.

- [ ] **Step 2: Run the install test and verify RED**

Run: `cargo test --test install installs_to_final_slot_then_records_state_and_sets_first_default`

Expected: compilation fails because `DownloadProgress` and the callback parameter do not exist.

- [ ] **Step 3: Add the byte-progress interface**

Define and export:

```rust
pub trait DownloadProgress {
    fn advanced(&self, downloaded: u64, total: Option<u64>);
}

pub struct NoDownloadProgress;

impl DownloadProgress for NoDownloadProgress {
    fn advanced(&self, _downloaded: u64, _total: Option<u64>) {}
}
```

Change the downloader contract to:

```rust
fn download(
    &self,
    url: &str,
    destination: &Path,
    progress: &dyn DownloadProgress,
) -> Result<(), WsdkError>;
```

Update all fake downloaders and installation calls consistently.

- [ ] **Step 4: Stream HTTP chunks and report cumulative bytes**

Replace `std::io::copy` with a fixed buffer loop:

```rust
let mut actual = 0_u64;
let mut buffer = [0_u8; 64 * 1024];
loop {
    let read = response.read(&mut buffer).map_err(interrupted)?;
    if read == 0 { break; }
    output.write_all(&buffer[..read]).map_err(interrupted)?;
    actual += read as u64;
    progress.advanced(actual, expected);
}
```

Keep the existing sync, HTTPS, length mismatch, timeout, and redaction checks unchanged.

- [ ] **Step 5: Run install and download tests**

Run: `cargo test --test install --test download`

Expected: PASS, including the signed-query redaction test.

- [ ] **Step 6: Commit the download contract**

```powershell
git add src/application/install.rs src/infrastructure/download.rs tests/download.rs tests/install.rs
git commit -m "feat: report JDK download byte progress"
```

### Task 3: Installation workflow events

**Files:**
- Modify: `src/application/install.rs`
- Modify: `src/application/mod.rs`
- Modify: `tests/install.rs`

- [ ] **Step 1: Write failing event-order tests**

Create a recorder implementing the wished-for API:

```rust
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ExpectedEvent { DownloadStarted, Verifying, Extracting, Completed }

#[derive(Default)]
struct RecordingInstallProgress(RefCell<Vec<ExpectedEvent>>);
```

Assert a new install emits all four events in order, and `already_installed_selector_does_not_download_or_upgrade` emits no events.

- [ ] **Step 2: Run tests and verify RED**

Run: `cargo test --test install`

Expected: compilation fails because `InstallProgress` and the progress-aware service constructor do not exist.

- [ ] **Step 3: Implement the observer and event ordering**

Define:

```rust
pub trait InstallProgress: DownloadProgress {
    fn download_started(&self, total: Option<u64>);
    fn verifying(&self);
    fn extracting(&self);
    fn completed(&self);
}

pub struct NoInstallProgress;
```

Pass `&dyn InstallProgress` to `InstallService::new`. Emit `download_started(package.archive_size)`, forward byte updates through the downloader, then emit `verifying`, `extracting`, and `completed` immediately before the corresponding workflow transitions. Return before emitting anything for an existing installation.

- [ ] **Step 4: Run event tests and verify GREEN**

Run: `cargo test --test install`

Expected: PASS with exact event ordering and no events for the short-circuit path.

- [ ] **Step 5: Commit application events**

```powershell
git add src/application/install.rs src/application/mod.rs tests/install.rs
git commit -m "feat: expose JDK installation progress events"
```

### Task 4: Interactive and plain CLI progress rendering

**Files:**
- Modify: `Cargo.toml`
- Create: `src/cli/progress.rs`
- Modify: `src/cli/mod.rs`
- Modify: `src/lib.rs`
- Modify: `src/main.rs`
- Test: `src/cli/progress.rs`

- [ ] **Step 1: Write failing plain-renderer tests**

Test a `PlainInstallProgress<W: Write>` with a byte buffer and assert exact stable lines:

```rust
progress.resolving(&selector);
progress.download_started(Some(1024));
progress.advanced(1024, Some(1024));
progress.verifying();
progress.extracting();

assert_eq!(
    String::from_utf8(output).unwrap(),
    "Resolving temurin-21...\nDownloading temurin-21...\nVerifying checksum...\nExtracting...\n"
);
```

Also assert the bytes contain neither `\x1b` nor `\r`, and unknown total size produces the same stable download phase line.

- [ ] **Step 2: Run the renderer tests and verify RED**

Run: `cargo test cli::progress::tests`

Expected: compilation fails because the progress module does not exist.

- [ ] **Step 3: Implement plain rendering and shared event delegation**

Create an enum that implements `InstallProgress` and delegates to either `PlainInstallProgress<&mut dyn Write>` or an interactive renderer. Ensure `download_started` prints once in plain mode and byte updates print nothing.

- [ ] **Step 4: Add and implement interactive indicatif rendering**

Add:

```toml
indicatif = "0.17"
```

Use `ProgressBar::new(total)` with `{bar} {percent}% {bytes}/{total_bytes} {bytes_per_sec} ETA {eta}` for known sizes and `ProgressBar::new_spinner()` with `{spinner} {bytes} {bytes_per_sec}` for unknown sizes. Set a steady tick for the spinner, use `ProgressDrawTarget::stderr_with_hz(10)`, and call `finish_and_clear()` before each later phase or propagated error.

- [ ] **Step 5: Route stdout and stderr through the CLI boundary**

Change the CLI boundary to:

```rust
pub fn run<I, S>(
    args: I,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    interactive_stderr: bool,
) -> Result<(), WsdkError>
```

Have `src/main.rs` determine interactivity with `std::io::IsTerminal` before locking stderr. Update `src/lib.rs` to forward stderr and the boolean, and to write the final error only after the progress renderer has been dropped/cleared. Emit `Resolving <selector>...` before metadata loading. Send cached metadata notices to stderr.

- [ ] **Step 6: Run focused CLI and renderer tests**

Run: `cargo test cli::progress::tests cli::tests`

Expected: PASS; plain output has no ANSI or carriage returns.

- [ ] **Step 7: Commit terminal rendering**

```powershell
git add Cargo.toml Cargo.lock src/cli/progress.rs src/cli/mod.rs src/lib.rs src/main.rs
git commit -m "feat: show progress during JDK installation"
```

### Task 5: Documentation, regression coverage, and final verification

**Files:**
- Modify: `README.md`
- Modify: `tests/cli.rs`
- Modify: `tests/powershell/Run-Tests.ps1` only if its assertions require the new stderr split

- [ ] **Step 1: Add CLI regression assertions**

Add binary-level assertions that help calls still succeed, malformed selectors keep exit code 2, and list/install diagnostics never alter the JSON-only `use --env-json` and `default --env-json` stdout contract. Keep public-network access out of routine tests.

- [ ] **Step 2: Update user documentation**

Document the `Selector / Version / Status` output, show selector reuse in commands, explain interactive installation progress and plain redirected output, and state that `use` still requires a preinstalled selector.

- [ ] **Step 3: Run formatting and static analysis**

Run: `cargo fmt --check`

Run: `cargo clippy --all-targets --all-features -- -D warnings`

Expected: both exit 0 with no warnings.

- [ ] **Step 4: Run all Rust tests**

Run: `cargo test --all-targets --all-features`

Expected: all tests PASS; the ignored live-feed test remains ignored unless explicitly selected.

- [ ] **Step 5: Run PowerShell integration tests**

Run: `powershell -NoProfile -ExecutionPolicy Bypass -File tests\powershell\Run-Tests.ps1`

Expected: all PowerShell assertions PASS on Windows.

- [ ] **Step 6: Review the final diff**

Run: `git diff --check`

Run: `git status --short`

Expected: no whitespace errors and only intentional source, test, documentation, and plan changes; the user's existing `.idea/` remains untouched.

- [ ] **Step 7: Commit documentation and regression coverage**

```powershell
git add README.md tests/cli.rs tests/powershell/Run-Tests.ps1 docs/superpowers/plans/2026-07-24-cli-install-experience.md
git commit -m "docs: describe actionable list and install progress"
```
