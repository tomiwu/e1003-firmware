# Architecture review
Reviewer: Claude Opus 4.8

Scope note: I read only the files you listed. I did not open `AGENTS.md` or `.github/workflows/ci.yml`. I inferred the template CI jobs and the CRAP gate from `standards/rust.md` and `docs/TEMPLATE-COPY.md`.

## Findings

| # | Severity | Area | Finding | Proposed fix |
|---|---|---|---|---|
| 1 | critical | Flash / partitions | PRD §4 claims 32 MB flash. ADR 0007 notes the stock header says 16 MiB. The partition table needs ota_0 8M + ota_1 8M + storage 8M = 24 MiB. This does not fit 16 MiB. No issue checks the real flash size before the partition table (issue 025). | Measure flash size in HW issue 026 (backup) first. Block issue 025 on 026. If 16 MiB, use 4M/4M OTA + 4M storage. |
| 2 | high | Issues / core | ADR 0004 and test §12.1 need a pure refresh-policy function in `e1003-core`. No issue implements or tests it. Issue 024 only integrates it in `e1003-fw`. | Add a core issue "refresh policy pure function", blocked by #8 and #17. Keep 024 as fw integration. |
| 3 | high | Issue numbering | INDEX says the PRD is GitHub issue #1. The table uses "#1" to mean issue 001 (Repo/CI). On publish the "Blocked by" links will point to the PRD, not to 001. | Renumber on publish. Rewrite every "Blocked by" line. Do not reuse "#1" for both. |
| 4 | high | CI / CRAP gate | `standards/rust.md` template table lists jobs `format, lint, test, crap` with CRAP < 4. ADR 0009 and PRD D22 list `fmt, clippy, test, deny, xtensa-build, privacy` and drop CRAP. The required job set and the ci.yml skeleton job names are ambiguous for branch protection. | Pick one set (ADR 0009). Delete the template CRAP rows from `standards/rust.md`. Make ci.yml job names match the ADR names. |
| 5 | high | Privacy guard | ADR 0005 QR rows are base64. They will trip `long-base64`. Invented IBANs in payment fixtures (issue 016) will trip `iban-pl` / `bank-account-pl`. The fixture `_note` marker does not exempt steps 1–2. `scripts/privacy-allowlist.txt` is referenced but not inventoried in TEMPLATE-COPY. | Commit `scripts/privacy-allowlist.txt`. Add entries for QR and payment fixtures. Confirm the file exists. |
| 6 | medium | Wake sources | D13 puts Refresh GPIO3 and white GPIO4 on EXT1. The parity checklist (§13) lists only GPIO4 as a wake pin. It is unclear if the green Refresh button wakes the device. | Decide. If yes, add GPIO3 to EXT1 ANY_LOW. Fix the parity checklist. |
| 7 | medium | Buttons | §4 lists two white buttons (GPIO4, GPIO5). The parity checklist defines an action for GPIO4 only. GPIO5 has no function. | Assign GPIO5 (for example previous/next month) or mark it unused for the first release. |
| 8 | medium | OTA tests | OTA and rollback (issue 025) live only in `e1003-fw`. §12.5 gives the fw crate no host tests. No HW issue validates an OTA update and a rollback on the device. | Move the SHA-256 check into core for host tests. Add a HW issue for OTA + rollback. |
| 9 | medium | Scripts | `privacy-scan.sh` needs `scripts/precommit.sh`, `scripts/install-hooks.sh` and `scripts/privacy-allowlist.txt`. TEMPLATE-COPY does not list them. | Inventory and commit these files. Issue 001 must add them. |
| 10 | low | Standards conflict | The template rule says add `#![forbid(unsafe_code)]` to all binaries. `e1003-fw` needs `unsafe` for FFI and RTC memory. The project rule forbids unsafe only in driver and core. | Keep the project rule. Remove the "all binaries" wording from the template section. |
| 11 | low | Naming | The OTA host is called "home NVR" (ADR 0007), "home server" (open item 6) and "OTA host" (ARCHITECTURE). PRD mixes "32 MB" and "32 MiB". | Use one term and one unit. |
| 12 | low | Fonts vs privacy | The committed glyph atlas (ADR 0006) could trip `long-base64` or `long-hex` if stored as text. | Commit the atlas as a binary blob. The scanner skips binary files. |

## Questions for tomiwu

1. **What is the real flash size, 16 MiB or 32 MB?** Recommended: do the full backup (HW 026) first. Set `partitions.csv` only after the size is known. Plan a 16 MiB fallback layout.
2. **Which CI job set is final, and do we keep the CRAP gate?** Recommended: use ADR 0009 and drop CRAP. Keep coverage ≥ 80 %. Fix `standards/rust.md` and the ci.yml job names to match.
3. **Does the green Refresh button (GPIO3) wake the device from deep sleep?** Recommended: yes. Add GPIO3 to EXT1 ANY_LOW. Correct the parity checklist.
4. **What does the second white button (GPIO5) do?** Recommended: give it previous/next month, or mark it unused for release 1.
5. **Do we add a core refresh-policy issue and a device OTA/rollback test issue?** Recommended: yes to both. Split issue 024.
6. **Do we commit a privacy allowlist for QR and payment fixtures?** Recommended: yes. Add allowlist rules for base64 QR rows and invented IBANs, so valid fixtures pass.

## Notes from the owner bot (not part of the independent review)
- Run: `claude -p --model opus` (Claude Code 2.1.197), read-only tools, 2026-11-01 13:11 Europe/Warsaw. First try at 12:46 hit the Claude session limit; retry after the reset.
- Findings 5 and 9: `scripts/privacy-allowlist.txt`, `scripts/precommit.sh` and `scripts/install-hooks.sh` already exist in the repo. They are not template files, so TEMPLATE-COPY does not list them. The allowlist has no entries for QR rows and invented IBANs yet (question 6 is still valid).
- Finding 3 is already noted in docs/issues/INDEX.md (rewrite "Blocked by" lines on publish).
