# PR #50 maintainer review follow-up

The review examined the tree between main `52fa323` and candidate `72875ee`. The follow-up keeps Phase B.2 active and records the review dispositions against the source and checks that support them.

## T-067 proposed evidence disposition

Keep the accepted whole-phase gate and the existing Track B.2-4 exit criteria. Record the opening T-067 item as partially verified, with the original real-EL0 rejection coverage open. The existing named host cases cover the rejection outcomes. Ordinary QEMU covers the real trap and valid mapping, feature-disabled syscall decode, and exit. Synthetic traces cover the smoke parser. The three original rejection cases have no combined real-EL0, real-BSP execution evidence.

Proposed carry-forward is to settle and verify the open integration evidence before expanding the production EL0 surface to a new capability operation, user buffer or untrusted image. Apply that gate at the earliest such change, with T-067 retaining ownership until it is assigned to an implementing task. The first authorized merge remains subject to the maintainer's decision on this evidence disposition. ADR-0040 option A and the documented track exit criteria remain in effect.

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
Security-Review: b2step9_r2_security at 6551167
Audit: UNSAFE-2026-0030, UNSAFE-2026-0034
```

Check the exact final message with `git interpret-trailers --parse` before confirming squash. Include the independent PR follow-up security reviewer once the review is recorded.
