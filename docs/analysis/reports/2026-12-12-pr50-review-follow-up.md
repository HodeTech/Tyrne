# PR #50 maintainer review follow-up

The review examined the tree between main `52fa323` and candidate `72875ee`. The follow-up keeps Phase B.2 active and records the review dispositions against the source and checks that support them.

## T-067 approved evidence disposition

Keep the accepted whole-phase gate and the existing Track B.2-4 exit criteria. Record the opening T-067 item as partially verified, with the original real-EL0 rejection coverage open. The existing named host cases cover the rejection outcomes. Ordinary QEMU covers the real trap and valid mapping, feature-disabled syscall decode, and exit. Synthetic traces cover the smoke parser. The three original rejection cases have no combined real-EL0, real-BSP execution evidence.

On 2026-12-12 the maintainer approved this partial disposition and required the remaining integration evidence before the first production EL0 scope expansion involving capability authority, a user buffer or an untrusted image. T-067 retains ownership until an implementing task takes the obligation. [The dated ADR-0040 note](../../decisions/0040-phase-b2-consolidation-bridge.md#2026-12-12--el0-integration-evidence-carry-forward) preserves option A and the Track B.2-4 exit criteria. The evidence and merge decisions are tracked separately.

## Other findings

- Scheduler registration must document the caller's slot and generation ownership for the full registration lifetime, including blocked tasks.
- The QEMU BSP must directly verify the exact address-range error and unchanged allocation and mapping state at its geometry boundary.
- Continue the weekly console-on series and bind reports to the observed workload and ELF digest. Use a portable name for the build path.
- Complete the fake MMU bulk invalidation contract, unsafe audit review attribution, architecture cross-checks and reproducible stack evidence.

## Corrected behavior and verification

| Finding | Follow-up and evidence |
|---|---|
| Scheduler ownership | Document the given handle's lifetime and slot exclusivity in all three unsafe registration contracts and in the architecture chapter. The existing queue-capacity and stack-geometry behavior is retained. |
| BSP MMU address rejection | The opt-in EL1 regression uses the real BSP methods and a private, never-installed root. It verifies the last and first excluded TTBR0 and IPS boundaries, the exact error across map/unmap/translate, unchanged leaves and no provider calls on rejection. It reclaims the scratch frames after invalidation. The ordinary kernel feature configuration stays the same. The existing required QEMU job verifies the test's exact success marker. |
| Weekly benchmark and path privacy | Build the weekly debug ELF with the console enabled. Each timed sample must show one exact greeting. Ordinary reports record the observed greeting state, reject mixed samples, retain the ELF SHA-256, and use a portable target path. Synthetic controls cover twelve cases. Local ordinary QEMU reports observed three valid samples for each console state using an absolute target directory, verified distinct ELF identities and reproduced the expected refusal of a mismatch. |
| Test allocator contract | `FakeUserMem` now discharges its batched map tokens with one complete invalidation. The test checks exactly one full invalidation and zero per-address invalidations. |
| Review, evidence and docs | Append the scoped reviewer's identity, reviewed revision and report to applicable unsafe entries. Correct the security heading, typed pointer example, and zero-length console wording. The [Git-based stack bundle rebuild](../../guides/review-evidence.md#reproduce-the-pr-50-svc-stack-bound) independently reproduced all eight recorded stack results with 2,080 bytes as the smallest static margin. |

Host debug passed 396 unit tests and five doctests. Release passed 395 unit tests and five doctests. Test-HAL Miri passed 63 unit tests and three doctests. The exact four EL0 host checks ran. The dedicated EL1 MMU regression passed build, Clippy and guest smoke. [PR CI for the reviewed starting revision](https://github.com/HodeTech/Tyrne/actions/runs/48940165822) passed all seven jobs at `72875ee`. Its result applies to the originally reviewed candidate.

## Squash review attribution

Git recognizes only `Audit: UNSAFE-2026-0030` in the historical `ed3b393` trailer block. The T-067 security approval is attributed to `b2step9_r2_security` at `6551167` in the [Step 9 review](../reviews/security-reviews/2026-12-12-phase-b2-step9.md). Keep the squash trailers contiguous in the eventual merge message:

```text
Refs: ADR-0040, ADR-0045, ADR-0047, ADR-0048
Security-Review: b2step9_r2_security at 6551167, pr50_r2_security at 679e9d6
Audit: UNSAFE-2026-0030, UNSAFE-2026-0034
```

The three-line trailer block passed `git interpret-trailers --parse`. Check the actual final message again before confirming squash.

## Independent review rounds

Round 1 reviewed `82333e6`. `pr50_r1_code` and `pr50_r1_security` requested stronger witnesses for pre-walk rejection. The correction checks the first excluded VA against a distinct low-page mapping, and separately checks an invalid VA and invalid PA whose indices reach a virgin L0 branch. The provider count observes attempted allocations even if the scratch pool is full. It also retains the prior mapped and unmapped translation witnesses. The strengthened fixture passed QEMU and Clippy.

The code review reproduced an ELF attribution issue using ordinary synthetic input files. The harness now takes a private byte snapshot before any iteration, hashes it, and passes it to every boot. Tests replace the original Cargo file while the harness runs and ensure the two sample launches retain the original digest and workload. A late greeting after the timing marker fails the benchmark. The bounded PL011 amendment now links the prior separate security approval.

Both reviewers independently reproduced the eight historical stack bounds and verified the isolated EL1 fixture. The security reviewer independently verified the existing local raw archive's outer digest and all 530 payloads. The Git-based reproduction supplies reviewer-accessible stack inputs and does not depend on that archive. The archived historical raw streams remain local.

Round 2 code reviewer `pr50_r2_code` approved `679e9d6` with no blocking findings. All twelve performance fixtures, ordinary on/off reports, debug and release host tests, named EL0 and disabled-release guards, and the dedicated EL1 fixture passed. The reviewer rebuilt the eight ordinary BSP profile/feature combinations at both `24b3a74` and `679e9d6`. Each pair had matching `.text` digests and static bounds. The minimum margin remained 2,080 bytes.

Round 2 security reviewer `pr50_r2_security` approved `679e9d6`. Capability authority, trust boundaries, memory safety, kernel-mode discipline, logging and the v1 threat model passed. Cryptography and new dependency reviews were inapplicable. The review verified all four named host boundary cases, the exact EL1 mapper fixture, the fake MMU batch invalidation, the performance inputs, the local archive's 530 payloads and the eight stack bounds. The QEMU job now installs Clippy explicitly on its pinned nightly, which resolves a Low toolchain setup dependency found in this round. Actionlint confirmed the updated job. There are zero unresolved follow-up review findings. The approved T-067 evidence obligation stays open until its production trigger.
