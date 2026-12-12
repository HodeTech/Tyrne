# Infrastructure

How Tyrne is built, how its dependencies are managed, what its CI gates are, and what promises the build system makes about the output. This standard is aspirational in places — not all of it is wired up yet — but it establishes the bar so that each piece of infrastructure is built to the standard rather than evolved ad-hoc.

## Scope

- Toolchain (Rust version pinning).
- Dependency policy (adding, upgrading, auditing).
- Continuous integration (what runs, what gates merges).
- Supply-chain security (`cargo-vet`, `cargo-audit`, SBOM).
- Reproducibility of builds.
- Branch protection and merge rules.
- Secrets management.

## Toolchain

- **Pinned nightly Rust via `rust-toolchain.toml`** at the repository root. The file specifies the exact nightly date and the components required (`rust-src`, `rustfmt`, `clippy`, `llvm-tools-preview` as needed).
- The pinned nightly is bumped deliberately, via a dedicated PR, with a commit message explaining the upgrade. Do not update the toolchain as a side effect of other changes.
- `Cargo.lock` is format `version = 4`, which requires a reasonably recent Cargo (Rust 1.78+). The pinned nightly is far newer than that floor, so this is not a constraint today; it is recorded here only so that, should an external contributor on an older Cargo ever appear, the minimum is known.
- The kernel jobs run against the pinned nightly only — the same toolchain `rust-toolchain.toml` selects for every in-repo `cargo` invocation (its override beats `rustup default`). The `lint-and-host-test`, `kernel-build`, `miri`, and `coverage` jobs all select the pin explicitly. Multiple-toolchain matrices are not useful for a `no_std` kernel that requires nightly.
- One additional job, `host-stable-check`, runs `cargo +stable build` and `cargo +stable host-test` over the host-buildable crates (workspace `default-members`: kernel, hal, test-hal; the bare-metal BSP is excluded because it needs nightly). It is a deliberate "host crates compile and pass tests on stable Rust" gate, not a kernel build. It deliberately does **not** run clippy/fmt with `-D warnings`: `clippy::pedantic` is `warn` workspace-wide and stable is a rolling toolchain, so a future stable release could add a pedantic lint that reddens the gate with no code change of ours — lint/format enforcement therefore lives only on the pinned-nightly jobs. See [ci.md](../guides/ci.md).
- Cross-compile targets are installed with `rustup target add` per CI job:
  - `aarch64-unknown-none` (primary kernel target; the only target pinned in `rust-toolchain.toml`).
  - `aarch64-unknown-none-softfloat` (added on demand if FP-trap behaviour ever requires it; not pinned and not used by any current job).
  - Additional targets added as tiers 2+ come online.

## Dependency policy

Every crate added to the workspace is a trust decision. The policy makes the decision explicit.

### Adding a new dependency

A PR that adds a dependency must:

1. **Justify the dependency** in the PR description. What does it do, why is it needed, what is the alternative of writing it ourselves?
2. **Record size and graph impact.** Lines of Rust added; number of transitive dependencies pulled in.
3. **Run `cargo-vet` certification** — either consume an existing audit from a trusted peer, or produce an audit entry (small crates) or a delta audit (incremental change).
4. **Confirm `no_std` compatibility** for kernel-linked crates.
5. **Confirm license compatibility** — Apache-2.0, MIT, MIT/Apache-2.0 dual, BSD-2/3, ISC, MPL-2.0 are acceptable. GPL-licensed crates are rejected unless the dependency is build-time-only and the output is not linked.
6. **Pin the version** in `Cargo.toml` with a caret range that reflects the actual compatibility tested. Do not use `"*"`.

### Trust categories

We classify dependencies into four categories:

| Category | Examples | Review depth |
|----------|----------|--------------|
| **Foundational** | `aarch64-cpu`, `volatile-register`, `bitflags` | Full audit. Changes reviewed like kernel code. |
| **Maintained by recognized groups** | `rust-lang` crates, `oxidecomputer` crates, `rust-embedded` crates | `cargo-vet` import, delta audits on upgrades. |
| **Maintained by individuals** | Most of crates.io | Scrutinize; prefer to inline or vendor if small. |
| **Dev-only / build-only** | `cargo-geiger`, test harnesses | Ordinary review; not linked into shipped binaries. |

### Upgrades

- Patch and minor upgrades reviewed for changelog highlights.
- Major upgrades reviewed as if the dependency were being added new. `cargo-vet delta` is the primary tool.
- **Do not run `cargo update` as a routine housekeeping commit.** `Cargo.lock` updates are deliberate, scoped, and reviewed.

### Removal

Removing a dependency (replacing with in-tree code or dropping the feature it enabled) is encouraged whenever the dependency is thin or unmaintained. Deletion PRs are low-ceremony.

## Continuous integration

CI was set up in Phase 4 (completed 2026-04-23); the gates below define the bar. The list distinguishes gates that are **enforced today** from gates that are **planned but not yet enforced** so a reader can tell what actually blocks a merge.

### Required gates (enforced by the current branch protection)

These map directly to jobs that exist in [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml):

- `cargo fmt --all -- --check` (`lint-and-host-test`).
- Offline documentation consistency and both isolated Python3.9+ stdlib fixture suites (`python3 tools/check-docs.py`, `python3 tools/test-check-docs.py`, `python3 tools/test-docs-metadata.py`) are failing steps in the same `lint-and-host-test` job under Accepted ADR-0043. This adds no required status context or app-binding change; see [supported checks and limits](../guides/ci.md#documentation-consistency).
- Separate offline stored-repository footprint and real temporary-Git fixtures (`python3 tools/check-repo-footprint.py`, `python3 tools/test-repo-footprint.py`) run as failing steps in that existing lint job under Accepted ADR-0044. Its checkout supplies full history so historical add-then-delete artifacts are checked; no context/app/permission change. See [limits and input contract](../guides/ci.md#repository-footprint).
- Clippy with `-D warnings`: `host-clippy` (`clippy --all-targets -- -D warnings` over `default-members`) for the host crates; `kernel-clippy` (`clippy --target aarch64-unknown-none -p tyrne-bsp-qemu-virt -- -D warnings`) for the bare-metal BSP; and `cargo clippy -p tyrne-user -p tyrne-userland-hello --target aarch64-unknown-none -- -D warnings` for the bare-metal userland, after its image build in `kernel-build`. These are distinct target-aware commands; the BSP has no host test target.
- Validate workflow syntax with actionlint 1.7.12 in the fast lane. Verify the pinned Linux x86-64 archive digest before use.
- `shellcheck tools/*.sh` at default severity (`lint-and-host-test`), with `shellcheck --version` printed in the log. Suppress only demonstrated false positives with a scoped directive and a reason.
- Isolated expected-failure lint probes (`tools/test-ci-gates.sh --shell` / `--userland`) assert that the corresponding real commands reject a deliberate regression with the expected diagnostic. Their success confirms rejection, not a failure of the production gate.
- `cargo test` — host-runnable unit and integration tests over `default-members` (`lint-and-host-test`; re-run on stable by `host-stable-check`).
- `cargo test --release` over `default-members` and `tools/check-release-tests.sh` requiring both named feature-disabled console tests. `tools/test-ci-gates.sh --release` verifies that the guard rejects a missing named test in a disposable copy. Feature-enabled debug and release tests exercise the console with both optimization profiles under [ADR-0031](../decisions/0031-initial-syscall-set.md#2026-12-12--explicit-debug-console-build-intent).
- `cargo kernel-build` and `cargo kernel-build-release` — debug and release kernel ELFs build clean for `aarch64-unknown-none`, each after its matching userland image (`kernel-build`). Release kernel clippy also denies warnings: `cargo clippy --release --target aarch64-unknown-none -p tyrne-bsp-qemu-virt -- -D warnings`.
- Debug `perf-bench` build and clippy: restore the debug image with `tools/build-userland.sh` immediately before `cargo build --target aarch64-unknown-none -p tyrne-bsp-qemu-virt --features perf-bench`, then `cargo clippy --target aarch64-unknown-none -p tyrne-bsp-qemu-virt --features perf-bench -- -D warnings` (`kernel-build`). Do not append Cargo flags to the existing lint alias after its `--` delimiter.
- Host crates build and test clean on **stable** Rust (`host-stable-check`); lint/format enforcement is nightly-only (see the job note above).
- Miri (Stacked Borrows) over the host-test suite (`miri`) — see §"Miri as a blocking gate" below.
- Native ARM workspace check/clippy/test/Miri on `ubuntu-24.04-arm` (`arm64-host-check`), excluding only the BSP. Verify the actual ARM machine and Rust host; run the isolated arch-only hello clippy rejection probe after positive clippy. All four commands are mandatory; see [ci.md](../guides/ci.md#why-an-arm64-host-job) for exact commands. Its live required-check registration and full-policy read-back completed on 2026-10-12 after hosted green and both fresh rounds.

- Debug/release QEMU validation including single-core EL0 smoke (`qemu-smoke`, display `QEMU debug + release smoke (nightly)`) after matching userland/kernel builds, with `--int`. Debug requires greeting/exit/completion; release requires exit/completion and forbids greeting. Both reject panic/CPU-fault traces; explicit Bash/pipefail preserves smoke failure through `tee`, with an inherited-shell rejection guard. Synthetic trace fixtures and three isolated real kernel mutations must demonstrate intended rejection. Always-uploaded diagnostic artifacts retain production/probe traces and metadata for 14 days. The [CI guide](../guides/ci.md#guest-smoke-and-diagnostic-artifacts) lists the additional SMP, admission, binding, timer, preemption, IPC, translation and linked stack checks in the same required job. Live required-check registration was completed on 2026-10-12 after corrected remote green and both fresh rounds, recorded in [T-034](../analysis/tasks/phase-b2/T-034-ci-qemu-smoke-job.md).

### Planned gates (not yet enforced)

These appear in the release/standards prose but have **no CI job yet**; do not assume a green CI exercised them.

- `cargo audit` — fails on known advisories; `cargo-audit` database refreshed weekly in CI. *(Currently dormant: `Cargo.lock` carries zero external dependencies, so the gate would be a no-op today. Wired in once the first external dependency lands per [add-dependency](../../.agents/skills/add-dependency/SKILL.md).)*
- `cargo vet check` — fails if any dependency is not audited. *(Same dormant conditional as `cargo audit` above — zero external deps today.)*

### Advisory gates (warn, do not block)

- `cargo-geiger` report — records `unsafe` counts, compared against the audit log.
- Coverage delta (via `cargo llvm-cov`) — informational and excluded from the versioned required policy. `continue-on-error: true` permits workflow success despite job failure; it does not specify a coverage floor or a particular UI conclusion. T-011 is already complete. An enforcing floor requires a separately reviewed baseline/policy and workflow change; see [ci.md](../guides/ci.md#when-does-the-coverage-job-start-gating).
- Weekly boot-to-end performance reports — Monday 03:17 UTC plus dispatch and targeted development validation, separate from PR CI. Failed measurements are visible failed workflows; no timing-regression threshold or required check is claimed. See [ci.md](../guides/ci.md#weekly-performance-reports).
- Binary size delta (`cargo bloat`) — informational; large increases prompt a question.

### Miri as a blocking gate

The `miri` job runs the host-test suite under Stacked Borrows on the pinned nightly and does **not** set `continue-on-error` — a Miri regression is a hard stop. It is intended as a blocking gate, with particular weight on changes under `kernel/src/sched/**` and `kernel/src/ipc/**`, where aliasing and `unsafe` invariants are densest (see ADR-0021 / UNSAFE-2026-0014). The documentation checker in `lint-and-host-test` reconciles source audit-tag references with Active/Removed log metadata under ADR-0043. It does not prove every unsafe block has a current `SAFETY:` comment or is sound; complete coverage and invariant review still follow [unsafe-policy.md](unsafe-policy.md).

**Required-status enforcement lives in GitHub classic branch protection.** Its complete supported definition is versioned in [main.json](../../.github/branch-protection/main.json); read-only export/check and explicit local additive-check apply use [branch-protection.py](../../tools/branch-protection.py). REST policy plus GraphQL-only deployment/review/actor flags and the no-rulesets baseline are captured. Unknown/unrepresentable policy or unexpected drift stops apply, and all app bindings/settings are preserved. CI receives no administrative credentials; offline fixtures validate safety boundaries. The [guide](../guides/ci.md#versioned-classic-branch-protection) documents commands, representability limits and the non-atomic external-administrator race.

### CI platform

- GitHub Actions is the default. Workflows live under `.github/workflows/`.
- Jobs currently repeat toolchain installation and cache setup directly in each workflow; no shared composite action exists.
- A top-level `permissions: contents: read` block applies least privilege to the auto-provisioned `GITHUB_TOKEN`: the pipeline reads the repo, runs checks and uploads diagnostic artifacts through runtime artifact credentials without widening token scope. A future job that genuinely needs wider GITHUB_TOKEN permissions must declare them at the job level rather than widen the workflow default.
- CI caches cargo data and `target/` keyed by toolchain and lockfile identity; every key and restore prefix includes `runner.os` and `runner.arch`, preventing cross-architecture restoration.
- Secrets never enter CI. If a future workflow needs a secret (e.g. publishing artifacts), it is scoped and rotated.

### Runners

- `ubuntu-latest` (x86_64) for the standard toolchain matrix.
- `ubuntu-24.04-arm` for mandatory native workspace check/clippy/test/Miri, including host-gated userland and excluding only the BSP; the job verifies the native machine/Rust host and has a 15-minute bound.
- `qemu-system-aarch64` from `qemu-system-arm` on the `ubuntu-latest` smoke runner; the job records its version and has a 20-minute bound. Debug and release retain the one-core smoke and qualify 1/2/3/4 CPUs with the linked QMP observer under [ADR-0050](../decisions/0050-qemu-secondary-start.md).
- Real-hardware jobs (Raspberry Pi lab, when it exists) are self-hosted runners, off the PR hot path, running on release cadence.

## Performance harness

`tools/perf-harness.sh` is the canonical source for boot-to-end timing claims. It wraps `tools/run-qemu.sh` in an iteration loop with a per-run watchdog, parses the kernel's `boot-to-end elapsed = X ns` emission out of each run's serial output, and prints `min / p10 / p50 / p90 / p99 / max / mean / stddev` in both ns and ms. It can be launched locally and by [performance.yml](../../.github/workflows/performance.yml): weekly Monday 03:17 UTC, manual dispatch and targeted development push validation, with 20 console-enabled debug iterations and 14-day report artifacts. This is informational and separate from the required guest smoke job; measurement failure is visible, timing changes have no merge threshold. Reports include the observed greeting workload, kernel ELF digest and portable path, full checkout SHA, tracked-worktree state, active Rust compiler/toolchain and QEMU/host metadata. Schedule/dispatch and first merged main evidence are verified after maintainer merge; see [ci.md](../guides/ci.md#weekly-performance-reports) for best-effort/inactivity semantics and re-enable commands.

### Usage

```text
tools/perf-harness.sh                                           # 20 iterations, debug build
tools/perf-harness.sh --iterations=K --timeout=SECONDS          # tune iteration count + per-run watchdog
tools/perf-harness.sh --release                                 # use the release ELF (forwarded to run-qemu.sh)
tools/perf-harness.sh --debug-console                           # require one greeting per timed sample
tools/perf-harness.sh --quiet                                   # suppress per-iteration progress
tools/perf-harness.sh --report=CONTEXT                          # also emit a markdown report under
                                                                # docs/analysis/reports/perf-baseline-YYYY-MM-DD-CONTEXT.md
```

Weekly CI uses `--require-all` and requires 20 valid samples and zero failures. Local exploratory runs allow partial samples by default. Such a run aborts non-zero if fewer than ⌈n/2⌉ of the `n` iterations produced a valid sample (i.e. the valid count must be at least half, rounding up — for odd `n` the threshold rounds up, so e.g. `n=5` requires ≥3 valid runs). Falling below that is treated as environmental (kernel image missing, QEMU not in PATH, host under heavy load) rather than a measurement worth aggregating.

### Reporting discipline

- **Cite the band, not a single sample.** When a PR's commentary needs a boot-to-end figure, run the harness and quote the `p10 / p50 / p90` triple plus the iteration count. A solitary `boot-to-end elapsed = X ns` from a single QEMU launch is not a load-bearing measurement; QEMU TCG's translation-cache behaviour gives ~15-30 % run-to-run variance and a single sample can fall anywhere in the band.
- **Single-run anecdotes from before this harness landed are preserved as historical record.** The 2026-04-21 / 2026-04-28 / 2026-05-07 perf reviews quote single-run figures; those numbers are not retroactively replaced — but every *new* perf claim cites a harness band.
- **Baseline reports under `docs/analysis/reports/perf-baseline-*.md`** are append-only artefacts. Re-baselines after a perf-relevant change land as fresh reports with a new context slug; old reports stay in place as the historical record.
- **Regression detection is currently manual** — the reviewer eyeballs the new band against the prior baseline. A future harness mode (sketched as `--baseline=<file>` accepting a previous `perf-baseline-*.md`, asserting the new `p50` / `p90` stay within a configured tolerance and exiting non-zero on regression) is the obvious next step once enough baselines exist to calibrate a sensible threshold; not in scope for v1.

### Counter caveat

The harness measures the kernel's `now_ns()` delta. The [runner](../../tools/run-qemu.sh) does not request [instruction counting](https://www.qemu.org/docs/master/devel/tcg-icount.html). With the default QEMU virtual clock, time advances with the host clock while the VM runs. Host scheduling and translation can affect the band. The numbers are useful for *relative* regression detection across a tight window of commits on the same host; they are not predictive of boot-time on real ARM silicon. When that question becomes load-bearing the harness gains a `--hardware` mode or the measurement moves to a self-hosted Pi runner — neither is in scope for v1.

## Supply-chain security

### GitHub Actions pinning

The dependency graph in `Cargo.lock` is the obvious supply-chain surface, but the CI pipeline itself runs third-party code on every push, so it gets the same discipline.

- **Every third-party action is pinned to a full 40-character commit SHA**, with the human-readable version in a trailing comment, e.g. `uses: actions/checkout@11bd71901bbe5b1630ceea73d27597364c9af683 # v4.2.2`. Tags (`@v4`, `@v2`) are mutable — a tag repoint silently changes what runs without any commit in this repo. A SHA cannot be moved.
- This matters most for actions that **download and execute a binary** into the build. `taiki-e/install-action` (used to install the pinned `cargo-llvm-cov`) is the load-bearing case: a tag repoint there would be arbitrary code execution in CI. SHA-pinning closes that gap, mirroring the `NIGHTLY_PIN` / `cargo-llvm-cov` version-pin discipline already applied to the tools those actions wrap.
- **Refresh path.** Action SHAs are bumped deliberately, not silently — the same posture as the toolchain pin. Bump them via Dependabot for GitHub Actions (planned — see [`.github/dependabot.yml`](#planned-when-first-external-dependency-lands) below) or a `pinact`-style tool that re-resolves each pinned tag to its current SHA in a reviewable PR. Each bump moves the SHA and updates the trailing `# vX.Y.Z` comment together, so the comment never drifts from the pinned commit.
- **No `permissions:` widening to satisfy an action.** If a third-party action asks for write scope, that is a signal to scrutinise it, not to widen the workflow token (see §"CI platform").

### `cargo-vet`

- Tracks, per dependency, whether it has been audited and by whom.
- Imports trusted audits from:
  - `rust-lang` — standard library adjacent crates.
  - `google` / `mozilla` — broad-use crate audits.
  - `bytecodealliance` — wasm/runtime crates.
  - `oxidecomputer` — embedded and kernel-adjacent crates.
- Local audits (our own) are stored in `supply-chain/audits.toml` and signed by the maintainer.

### `cargo-audit`

- Matches the dependency graph against RustSec advisories.
- A live advisory blocks merge. The PR author either upgrades past the advisory or vendors in a fix.
- False positives are rare; when they occur, the advisory is annotated with the reason for exception and a link to upstream discussion.

### SBOM

- A software bill of materials is generated per release (planned, Phase 5).
- Format: CycloneDX JSON.
- Published alongside the release artifacts.

### Reproducibility

**Required properties:** the bullets below state the reproducibility contract. **Current delivery status (2026-10-13):** source/toolchain pinning and build checks exist, but CI has no cross-run bit-for-bit binary comparison and does not certify absence of embedded host paths/timestamps. Those properties still require verification; a passing build alone is not reproducibility proof. Dependency audit tools remain planned as described above.

- Builds are reproducible given the same source tree, toolchain, and target.
- Build artifacts do not bake in timestamps, absolute host paths, or user names.
- Rust build flags avoid `*-cpu=native` in release builds; the target triple fully defines the ISA baseline.
- Binary outputs are compared across CI runs; an unexpected delta is investigated.

## Branch protection and merge rules

Current classic `main` protection is captured in [main.json](../../.github/branch-protection/main.json): six app-bound required checks, strict checking, linear history and conversation resolution; force pushes/deletion remain disabled. The existing solo-phase approving-review count remains 0 and admin enforcement remains false. T-034/T-036 added their checks only after remote green and both review rounds, with complete-policy read-back.

- Required exact display names and source-app binding 15368 are canonical in that JSON; coverage and performance are excluded. GitHub can accept successful, skipped or neutral required-check conclusions; their exclusion is deliberate informational policy, not a neutral-result restriction.
- Read-only export/check and explicit local apply commands are documented in [ci.md](../guides/ci.md#versioned-classic-branch-protection). Apply preserves every existing check/binding and non-status policy, rejects drift/unknown fields/rulesets and CI execution, and verifies full read-back. It has no atomic compare-and-swap guarantee.
- Future multi-contributor policy requires at least one PR approval (two for security-sensitive changes per [security-review.md](security-review.md)); it is not silently applied to the existing solo-phase baseline by this task.
- Force-push to protected `release/*` branches remains prohibited by policy.

## Secrets management

- The repository contains **no secrets**, ever.
- Keys, tokens, credentials, and development certificates are stored outside the repository in the maintainer's keyring or a secrets manager.
- CI secrets (if any) are GitHub Actions secrets, scoped to specific workflows, with periodic rotation.
- A leaked secret is treated as an incident: rotate, force re-auth everywhere the key was used, update the affected CI configurations, and record the incident for the review in [release.md](release.md).

## Configuration files

The lint set is canonical at [`code-style.md` §Lints](code-style.md#lints); every entry below either references that policy directly or layers narrowly on top of it. Keep both standards in sync when either changes.

### Present at HEAD

| File | Purpose |
|------|---------|
| `rust-toolchain.toml` | Pinned toolchain + required components. **Note:** `miri` is not listed in the components array; the Miri CI job adds it on-demand (`rustup toolchain install $NIGHTLY_PIN --component miri`), and a workspace-local `cargo +nightly miri test` invocation requires `rustup component add miri` once. |
| `rustfmt.toml` | Formatter config. |
| `clippy.toml` | Linter thresholds and allowed lints. |
| `.cargo/config.toml` | Target triples, linker flags per target. |
| `.github/branch-protection/main.json` | Full supported classic main policy, checked/exported locally; additive status-check apply only, no CI admin secret. |
| `.github/workflows/*.yml` | CI pipelines. Active jobs at HEAD: `lint-and-host-test`, `kernel-build`, `qemu-smoke`, `arm64-host-check`, `host-stable-check`, `miri`, `coverage`; separate informational `performance-report`. Third-party actions are SHA-pinned (see §"GitHub Actions pinning"). |

### Planned (when first external dependency lands)

| File | Purpose |
|------|---------|
| `supply-chain/config.toml` | `cargo-vet` trust imports and thresholds. |
| `supply-chain/audits.toml` | Local audits. |
| `.github/dependabot.yml` | Dependency PR automation. Covers two ecosystems: `cargo` (enabled once the first external crate lands) and `github-actions` (refreshes the SHA pins described in §"GitHub Actions pinning"). |

The `supply-chain/` directory does not exist at HEAD — see [add-dependency](../../.agents/skills/add-dependency/SKILL.md) for the trigger that creates it.

## Anti-patterns to reject

- Upgrading the toolchain silently in an unrelated PR.
- Using `cargo update` as routine housekeeping.
- Adding a dependency without justification or audit.
- Copy-pasting a `rustfmt::skip` without an explanation.
- Running CI with relaxed gates just to unblock a merge.
- Storing secrets in the repo, even encrypted.
- Self-hosted runners running code from untrusted PRs.

## References

- [ADR-0050 — QEMU peer admission and verification](../decisions/0050-qemu-secondary-start.md).

- [ADR-0044: Review evidence retention and delivery](../decisions/0044-review-evidence-retention.md).

- [ADR-0040: Phase B.2 consolidation and Track B.2-1 execution policy](../decisions/0040-phase-b2-consolidation-bridge.md).
- [ADR-0043: Documentation corpus consistency and planned ADR identities](../decisions/0043-documentation-corpus-consistency.md).
- `cargo-vet`: https://mozilla.github.io/cargo-vet/
- RustSec Advisory Database: https://rustsec.org/
- Reproducible Builds project: https://reproducible-builds.org/
- CycloneDX SBOM: https://cyclonedx.org/
- Rust `rust-toolchain.toml`: https://rust-lang.github.io/rustup/overrides.html
