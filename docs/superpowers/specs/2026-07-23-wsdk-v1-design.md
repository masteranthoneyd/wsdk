# wsdk V1 Design Specification

## 1. Document purpose

This document defines the first release of `wsdk`, a native Windows SDK version manager inspired by SDKMAN. It is the implementation contract for the next development agent.

The next agent must treat the decisions marked as V1 scope as fixed unless the user explicitly changes them. It must create an implementation plan before writing production code and must not silently expand the scope.

## 2. Product goal

`wsdk` lets a Windows developer install multiple JDK distributions, select a JDK temporarily for one PowerShell session, and set a persistent default JDK.

Typical usage:

```powershell
wsdk install java temurin-21
wsdk use java temurin-21
wsdk default java temurin-21
```

V1 supports Java only. V2 is expected to add Maven. Other SDKs are out of scope until there is a concrete requirement.

## 3. Supported environment

- Windows 10 and Windows 11 only.
- x86-64 only.
- Windows PowerShell 5.1 and PowerShell 7 or later.
- Per-user installation only.
- No administrator privileges required for normal install, SDK management, or uninstall.
- No support for CMD, Git Bash, WSL, Windows ARM64, Windows 7, or Windows 8.1 in V1.
- `wsdk.exe` must be a native executable and must not require a preinstalled JDK or JRE.

## 4. V1 functional scope

### 4.1 Commands

V1 exposes these commands:

```powershell
wsdk list java
wsdk install java <distribution>-<major>
wsdk use java <distribution>-<major>
wsdk default java <distribution>-<major>
wsdk current java
wsdk uninstall java <distribution>-<major>
wsdk version
wsdk help
wsdk <command> --help
```

Examples:

```powershell
wsdk list java
wsdk install java temurin-21
wsdk use java microsoft-17
wsdk default java temurin-21
wsdk current java
wsdk uninstall java microsoft-17
```

V1 does not include:

- Exact patch/build selection.
- Multiple patch versions of the same distribution and Java major.
- Upgrade or update commands.
- Self-update.
- Project-level configuration or automatic directory switching.
- Offline archive import.
- Registration of externally installed JDKs.
- Early-access, preview, Loom, or Valhalla builds.
- A dynamic plugin system.
- Automatic changes to IntelliJ IDEA project settings.

### 4.2 Supported distributions

V1 uses stable, user-facing distribution IDs:

| ID | Feed vendor/product meaning |
| --- | --- |
| `temurin` | Eclipse Temurin |
| `microsoft` | Microsoft Build of OpenJDK |
| `corretto` | Amazon Corretto |
| `zulu` | Azul Zulu Community |
| `liberica` | BellSoft Liberica JDK standard distribution |
| `openjdk` | Oracle-published GPL OpenJDK, not Oracle JDK |
| `graalvm-community` | GraalVM Community Edition |

The provider must use an explicit allowlist mapping. It must not derive command IDs blindly from `suggested_sdk_name` or expose every product returned by the Feed.

The following are explicitly excluded:

- Oracle JDK.
- Oracle GraalVM.
- JetBrains Runtime/JBR.
- JCEF builds.
- Liberica Full.
- JRE-only packages.
- Any special or preview variant not listed above.

## 5. Metadata source

V1 uses the public JetBrains JDK Feed:

```text
https://download.jetbrains.com/jdk/feed/v1/jdks.json
```

SDKMAN Broker is not used.

The JetBrains Feed is an external implementation detail, not the wsdk domain model. A `JetBrainsMetadataProvider` maps Feed DTOs into internal package records. No application service may depend on Feed DTOs.

Feed filtering rules for V1:

- Distribution is in the explicit allowlist.
- Package OS is Windows.
- Architecture is `x86_64`.
- Package is a JDK ZIP suitable for direct extraction.
- Release is stable GA, not preview or early access.
- Java major matches the requested major.
- If the Feed contains multiple eligible packages for the same distribution and major, choose the highest stable Java version using parsed Java version ordering, never lexical string ordering.

Required internal package data:

```text
distribution_id
distribution_name
java_major
resolved_version
os
architecture
archive_type
download_url
sha256
archive_size, when supplied
archive_root_prefix
java_home_relative_path
install_folder_name
preview flag
```

### 5.1 Metadata cache

Store the last successfully parsed Feed response under `%USERPROFILE%\.wsdk\metadata`.

- A successful online response is validated before replacing the cache.
- Cache replacement is atomic.
- A failed or malformed response never overwrites a valid cache.
- `list` may fall back to the cache when the network is unavailable and must say that cached metadata is being shown.
- `install` may use cached metadata if it contains the requested package and download URL.
- If neither online metadata nor a usable cache exists, fail with an actionable error.
- V1 does not promise a specific cache TTL; online access is attempted first for `list` and `install`.

## 6. User input and version semantics

The only V1 SDK selector syntax is:

```text
<distribution-id>-<java-major>
```

Examples: `temurin-8`, `temurin-17`, `temurin-21`, and `graalvm-community-21`.

Parsing must match a known distribution ID first, then parse the remaining suffix as a positive Java major. This is necessary because distribution IDs may contain hyphens.

The selector is a floating remote alias but a single local installation slot:

- During first installation, it resolves to the latest eligible stable package in the current Feed.
- The resolved full version is persisted in local state.
- Re-running `install` for an installed selector reports that it is already installed.
- It does not silently replace or upgrade the installed files when a newer patch appears in the Feed.
- `use`, `default`, and `uninstall` operate on the installed selector and never re-resolve it remotely.

## 7. Storage layout and local state

Default root:

```text
%USERPROFILE%\.wsdk\
├── bin\
│   └── wsdk.exe
├── shell\
│   └── Wsdk.PowerShell.psm1
├── candidates\
│   └── java\
│       ├── temurin-21\
│       ├── microsoft-17\
│       └── current\        Directory Junction
├── archives\
├── metadata\
├── state\
│   └── installations.json
├── logs\
└── tmp\
```

The root may become configurable in a later release. V1 uses the default path consistently.

`installations.json` is wsdk-owned state. Each record includes at least:

```json
{
  "schema_version": 1,
  "installations": [
    {
      "sdk": "java",
      "selector": "temurin-21",
      "distribution": "temurin",
      "major": 21,
      "resolved_version": "21.0.8+9",
      "java_home": "C:\\Users\\user\\.wsdk\\candidates\\java\\temurin-21",
      "source_url": "https://example.invalid/jdk.zip",
      "sha256": "...",
      "installed_at": "2026-07-23T10:00:00Z"
    }
  ]
}
```

Paths in the actual state must be valid local paths; the URL above is illustrative only. State writes must be atomic. The application must validate both state and expected files such as `bin\java.exe` and `bin\javac.exe` before reporting an installation as healthy.

## 8. Default and session selection model

### 8.1 Default selection

wsdk follows the SDKMAN `current` link model.

The installer sets user-level environment values once:

```text
JAVA_HOME=%USERPROFILE%\.wsdk\candidates\java\current
PATH includes %USERPROFILE%\.wsdk\candidates\java\current\bin
```

`wsdk default java temurin-21` atomically redirects the `current` Directory Junction to the installed `temurin-21` directory. It does not repeatedly rewrite `JAVA_HOME` to a concrete version path.

Rules:

- The target selector must already be installed and healthy.
- The Junction must never be left absent or half-updated after a failed operation.
- `default` updates the current PowerShell session as well as the Junction.
- If no default exists, installing the first JDK automatically makes it the default.
- If a default exists, installing another JDK does not change it.
- There is exactly one default Java selector in V1.

### 8.2 Temporary session selection

`wsdk use java microsoft-17` affects only the calling PowerShell process:

```text
JAVA_HOME=<concrete microsoft-17 installation path>
PATH=<concrete microsoft-17 bin>;<PATH with previous wsdk Java entries removed>
```

It must not modify `current`, user environment variables, or other PowerShell sessions.

Repeated `use` calls must not accumulate stale wsdk-managed Java `bin` entries in `PATH`. Only wsdk-owned candidate paths may be removed; unrelated Java paths installed by the user must not be deleted or rewritten.

### 8.3 Already running GUI applications

An already running process keeps its environment-variable strings. If its `JAVA_HOME` points at the stable `current` Junction, that string remains unchanged when the Junction is redirected, but later child processes that resolve the path can see the new target.

wsdk does not:

- Change the JVM already running IntelliJ IDEA.
- Restart IDEA, Maven, Gradle, or their daemons.
- Modify IDEA Project SDK or `.idea` files.
- Promise that already running GUI applications will immediately adopt a new default.

## 9. PowerShell integration and installer

`wsdk.exe` cannot modify its parent PowerShell process. The Windows installer therefore installs a thin PowerShell module and configures it to load automatically.

The user does not run an `init` command. After installation, the user opens a new terminal once and runs `wsdk` normally.

The wrapper behavior is:

- Normal commands delegate directly to `wsdk.exe` and preserve its exit code.
- `use` and `default` request a machine-readable environment delta from `wsdk.exe` and apply only validated environment assignments in the current PowerShell process.
- The wrapper must not evaluate arbitrary human-readable command output with `Invoke-Expression`.

The internal environment-delta contract should be structured JSON. For `use`, it contains the concrete installation path:

```json
{
  "set": {
    "JAVA_HOME": "C:\\Users\\user\\.wsdk\\candidates\\java\\temurin-21",
    "PATH": "C:\\Users\\user\\.wsdk\\candidates\\java\\temurin-21\\bin;..."
  }
}
```

For `default`, it contains the stable `current` Junction path:

```json
{
  "set": {
    "JAVA_HOME": "C:\\Users\\user\\.wsdk\\candidates\\java\\current",
    "PATH": "C:\\Users\\user\\.wsdk\\candidates\\java\\current\\bin;..."
  }
}
```

This distinction is required: a session selected by `use` remains pinned to its concrete version, while a session returned to `default` follows the `current` Junction.

The installer:

- Installs per user without elevation.
- Installs `wsdk.exe` and the PowerShell module.
- Adds `%USERPROFILE%\.wsdk\bin` to the user `PATH` exactly once.
- Adds the Java `current\bin` entry exactly once.
- Sets user-level `JAVA_HOME` to the `current` path.
- Configures both Windows PowerShell 5.1 and PowerShell 7+ profiles with marked, idempotent blocks.
- Creates a missing profile without replacing existing content.
- Does not change PowerShell Execution Policy.
- Detects a policy that prevents profile loading and reports an actionable warning.
- Tells the user to reopen existing terminals after installation.

The uninstaller:

- Removes only wsdk-owned profile blocks and user `PATH` entries.
- Removes `JAVA_HOME` only if its value still equals the wsdk-managed `current` path.
- Must not delete or rewrite unrelated profile content or environment entries.
- Must explicitly ask whether installed JDKs and cached data should also be removed; the default should preserve SDK data to avoid accidental large-data deletion.

The exact installer technology is an implementation-plan decision. It must satisfy these behavioral requirements and produce a conventional Windows installer/uninstaller.

## 10. Command behavior

### 10.1 `list`

`wsdk list java` shows one row per eligible distribution and Java major from the current metadata:

```text
Distribution        Java  Resolved version  Status
temurin              21    21.0.8+9          installed, default
temurin              17    17.0.16+8         available
microsoft            21    21.0.8            installed
graalvm-community    21    21.0.2            available
```

Status values are `available`, `installed`, and `installed, default`. The command indicates when cached metadata is used.

### 10.2 `install`

Installation pipeline:

```text
parse selector
  -> resolve eligible package
  -> check disk space when sizes are available
  -> download to unique temporary partial file
  -> verify SHA-256
  -> extract to unique staging directory
  -> locate and validate Java home
  -> atomically move staging directory into final selector directory
  -> atomically update local state
  -> set as default only when no default exists
```

Rules:

- Never expose an incomplete final installation directory.
- Never update local state before the final directory is valid.
- A checksum mismatch is a hard failure; the corrupt archive is not installed.
- ZIP extraction must reject absolute paths, drive-prefixed paths, `..` traversal, and entries escaping the staging directory.
- Validate `bin\java.exe` and `bin\javac.exe` after extraction.
- Download redirects are allowed only through HTTPS in the final resolved chain.
- A process-level lock prevents concurrent mutations of wsdk state and candidate directories.
- Interrupted `.partial` files and staging directories are safe to clean on a later run.

### 10.3 `use`

- Requires an installed, healthy selector.
- Does not access the network.
- Does not change the default Junction.
- Produces and applies the structured environment delta through the PowerShell wrapper.

### 10.4 `default`

- Requires an installed, healthy selector.
- Does not access the network.
- Redirects the `current` Junction safely.
- Updates the calling PowerShell through the structured environment delta.
- Prints that already running applications may need restart or may resolve the changed Junction only for future child processes.

### 10.5 `current`

Shows both current-session and default state:

```text
Current session: microsoft-17 (17.0.16)
Default:         temurin-21 (21.0.8+9)
```

The current session is determined from `JAVA_HOME` after canonicalizing known wsdk paths. If it cannot be mapped to an installed wsdk selector, show `external` or `none` without treating that as corruption.

### 10.6 `uninstall`

- Refuses to uninstall the selector targeted by `current`.
- Does not attempt to enumerate other shells temporarily using the selector.
- Removes only the selected wsdk-managed installation.
- Updates local state atomically after filesystem deletion succeeds.
- If deletion fails because files are locked, preserve the state record and report which path could not be removed.

## 11. Concurrency and recovery

All mutating commands acquire one per-user wsdk lock. V1 may serialize all mutations rather than implement fine-grained locks.

Required recovery properties:

- Two concurrent installs cannot write the same final directory.
- `default` cannot observe an installation before it is committed.
- A crash during download leaves only a partial temporary file.
- A crash during extraction leaves only a staging directory.
- A crash before state commit does not create a state record for an invalid installation.
- A crash while changing the default keeps either the old valid Junction or the new valid Junction.
- Startup may remove stale wsdk-owned temporary artifacts after verifying they are beneath `%USERPROFILE%\.wsdk\tmp`.

Do not recursively delete unresolved paths, user-supplied paths, the wsdk root, or any directory outside the explicitly validated temporary or selected candidate directory.

## 12. Error handling and output

Errors must be concise, actionable, and assigned stable nonzero exit codes by category. At minimum distinguish:

- Invalid command or selector.
- Unsupported distribution or Java major.
- Metadata/network failure.
- Download failure.
- Checksum failure.
- Unsafe or corrupt archive.
- Installation/state corruption.
- Target not installed.
- Target is the current default and cannot be uninstalled.
- Files locked or access denied.
- Concurrent operation in progress.
- PowerShell integration unavailable.

Example:

```text
Java temurin-21 is not installed.
Run: wsdk install java temurin-21
```

Normal human-readable output goes to stdout. Errors and diagnostics go to stderr. Progress output must work in an interactive terminal and degrade cleanly when stdout is redirected. Secrets, proxy credentials, and full signed download query strings must not be written to logs.

V1 should honor standard Windows/system proxy behavior used by the selected HTTP stack. Custom proxy commands and configuration are out of scope.

## 13. Rust implementation guidance

Recommended baseline:

```text
Rust stable
clap with derive
reqwest blocking with rustls TLS
serde and serde_json
sha2
zip
windows
junction
thiserror
tracing
```

Avoid Tokio in V1. Feed retrieval and one archive download are sequential operations, so blocking I/O keeps the implementation and native binary simpler.

Suggested source layout:

```text
src/
├── main.rs
├── cli/
├── application/
├── domain/
├── provider/jetbrains/
├── infrastructure/
└── error.rs
```

Architectural rules:

- `domain` never imports JetBrains DTOs, PowerShell concepts, or Windows APIs.
- `provider::jetbrains` owns Feed DTOs, filtering, and mapping.
- `application` owns business rules and transaction ordering.
- `infrastructure` owns HTTP, filesystem, checksum, ZIP, Junction, environment, locking, and persisted state.
- `cli` owns parsing and presentation only.
- Use traits only at boundaries that need substitution in tests or are expected to gain another implementation. Do not create a dynamic plugin framework.
- Validate all filesystem paths at the infrastructure boundary.

## 14. Testing and release acceptance

### 14.1 Unit tests

- Selector parsing, including hyphenated distribution IDs.
- Distribution allowlist mapping.
- Java version ordering.
- Feed filtering for OS, architecture, product, package type, and preview flags.
- Feed DTO-to-domain mapping.
- PATH cleanup and insertion without touching unrelated entries.
- State serialization, schema validation, and atomic replacement.
- Default/uninstall business rules.
- Error-to-exit-code mapping.

### 14.2 Integration tests

- Feed client against recorded fixtures, not the live Feed in routine tests.
- Download with redirects, interruption, wrong length, and checksum mismatch.
- Malicious ZIP traversal and absolute-path entries.
- Staged install commit and simulated failure at each transaction boundary.
- Metadata cache fallback and corrupt-cache handling.
- Concurrent mutation lock behavior.
- Junction creation, replacement, rollback, and target validation on Windows.
- Locked-file uninstall failure preserves state.

### 14.3 PowerShell tests

Run against Windows PowerShell 5.1 and PowerShell 7+:

- Module loads from the installed profile.
- Ordinary commands preserve output and exit codes.
- `use` changes only the current process.
- `default` changes the Junction and current process environment.
- Repeated `use` does not duplicate PATH entries.
- Profile installation and removal are idempotent and preserve user content.
- Structured environment output cannot inject arbitrary PowerShell code.

### 14.4 End-to-end acceptance

On a clean Windows 10/11 x64 user account without Java:

1. Install wsdk without elevation.
2. Open a new PowerShell.
3. Run `wsdk install java temurin-21`.
4. Verify it becomes the first default and `java -version` works.
5. Install a second supported selector and verify the default does not change.
6. Run `wsdk use` and verify only the current PowerShell changes.
7. Open another PowerShell and verify it still uses the default.
8. Run `wsdk default` and verify the `current` Junction changes.
9. Verify a new PowerShell uses the new default.
10. Verify uninstalling the default is refused.
11. Switch the default and successfully uninstall the former default.
12. Uninstall wsdk and verify unrelated profile and environment content remains intact.

Release CI must run Rust formatting, linting, unit tests, Windows integration tests, PowerShell 5.1 tests, PowerShell 7 tests, build the release EXE, and execute smoke tests against the built EXE.

## 15. Security requirements

- Require HTTPS for metadata and archive downloads.
- Verify the Feed-provided SHA-256 before extraction.
- Treat all Feed values, redirect targets, ZIP entry names, and state files as untrusted input.
- Prevent ZIP Slip and extraction outside staging.
- Do not execute downloaded scripts or binaries during installation.
- Do not invoke `java.exe` merely to validate an archive; validate its expected structure. Runtime execution may be an explicit end-to-end test after commit.
- Constrain destructive operations to canonical, validated wsdk-owned paths.
- Preserve existing user profile and environment content.
- Do not weaken PowerShell Execution Policy.

## 16. V2 compatibility constraints

V2 will add Maven. V1 must avoid Java-specific assumptions in shared installation transaction, cache, state, locking, and default-link infrastructure where doing so is straightforward. However, V1 must not build a speculative dynamic SDK plugin platform.

Expected Maven mapping:

```text
%USERPROFILE%\.wsdk\candidates\maven\<selector>
%USERPROFILE%\.wsdk\candidates\maven\current
MAVEN_HOME=%USERPROFILE%\.wsdk\candidates\maven\current
```

Maven metadata sourcing, selectors, and exact commands belong to a separate V2 specification.

## 17. Definition of done

V1 is done only when:

- All commands and semantics in this specification are implemented.
- The native `wsdk.exe` runs on a clean Windows 10/11 x64 machine without Java.
- The installer configures both supported PowerShell families without elevation.
- All supported JDK distributions are filtered through explicit mappings.
- Installation is checksum-verified, traversal-safe, transactional, and recoverable.
- `use` is session-local and `default` uses the `current` Junction model.
- Uninstall protects the default installation.
- The end-to-end acceptance flow passes using the built release artifacts.
- User documentation accurately states the behavior of already running GUI applications and the V1 exclusions.
