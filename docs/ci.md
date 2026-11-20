# CI

The workflow `.github/workflows/ci.yml` defines the required jobs. Do not rename a job.

## Local CI (`scripts/ci-local.sh`)

GitHub Actions can be blocked (billing, decisions R12 and R13). Then no merge happens without a green local run. The script `scripts/ci-local.sh` runs the same commands as `ci.yml`.

```
scripts/ci-local.sh <job>                 # one job
scripts/ci-local.sh all                   # all jobs in CI order, stops at the first failure
scripts/ci-local.sh --update-pr N all     # also writes the summary into PR N
scripts/ci-local.sh jobs                  # lists the sub-commands
```

Jobs: `format`, `lint`, `test`, `deny`, `build-xtensa`, `actionlint`, `privacy`, `secrets`.

- The script reads the pinned versions from `ci.yml` (gitleaks, espup toolchain, cargo tools, actionlint). A tool with another version fails the job.
- Before each job the script checks free disk on `/`. Below 6 GiB it stops with exit code 3. Set `E1003_CI_MIN_FREE_GIB` to test the guard.
- All jobs share one `CARGO_TARGET_DIR` (default `~/.cache/e1003-ci-local/target`). Set the variable to use another path.
- Job `privacy` takes the family names from `E1003_PRIVACY_NAMES` or from the file in `E1003_PRIVACY_NAMES_FILE`. The script never prints the names. The output mask also hides tokens.
- At the end the script prints a Markdown block between `<!-- ci-local:start -->` and `<!-- ci-local:end -->`. It has the job, result, time, commit SHA and tool versions.
- `--update-pr N` replaces only that block in the body of PR N with `gh pr edit`. It appends the block when the body has none. It does not merge and it does not change labels.

Exit codes: 0 pass, 1 job failed, 2 usage error, 3 not enough disk.

`scripts/test-ci-local.sh` tests the script. It checks that every job in `ci.yml` has a sub-command.

### build-xtensa runs on the host

The image `sandcastle:e1003-firmware` has the host tools for format, lint, test, deny, actionlint, privacy and secrets. It does not have espup, espflash, ldproxy or the Xtensa toolchain. Run `scripts/ci-local.sh build-xtensa` on the box host, not in the container. When `CARGO_TARGET_DIR` is set, the job reads the ELF from that directory.

The job also builds the firmware once per cargo feature in `fw/e1003-fw/Cargo.toml` (`build_fw_features`, issue 303). A new feature is built with no script change. `ci.yml` lists its feature builds by hand; `mic-test` is not in it yet.

## Pre-push hook (level 2 local CI)

`.githooks/pre-push` runs `scripts/pre-push-check.sh`. That script calls `scripts/ci-local-gate.sh all` for each tip commit SHA the push sends. A red result stops the push. A branch delete (local SHA all zeros) does not run the gate. Force-pushes run the same path.

Green results are cached by commit SHA under the common git dir (`e1003-pre-push-green/`). A second push of the same SHA skips the full suite. A new SHA always runs ci-local-gate.

Install with `scripts/install-hooks.sh` (`core.hooksPath=.githooks`). Worktrees inherit the path. `scripts/start-loop.sh` runs the installer.

Do not use `git push --no-verify`. The hook cannot stop `--no-verify`; the merge gate (level 3) covers that case.

## Merge gate record (level 3 local CI)

After a full `all` run, `scripts/ci-local.sh` and `scripts/ci-local-gate.sh` write a durable result file keyed by the exact 40-hex HEAD SHA. Default dir: `e1003-ci-local-results/` under the common git dir (override with `E1003_CI_LOCAL_RECORD_DIR`).

Each record has `sha=`, `result=pass|FAIL`, `recorded_at=`, and a job summary. A red run writes `result=FAIL` and never leaves a green record for that SHA.

`scripts/ci-local-merge-check.sh <full-sha>` exits 0 only when a green record exists for that exact SHA. A missing record, a red record, or a record for another SHA refuses the merge. This check lives in the merge script path, not in a Git hook, so `--no-verify` cannot skip it. A PR-body `<!-- ci-local -->` block alone is not enough.

`scripts/test-ci-local-merge-gate.sh` covers refuse/allow cases. It does not call `gh pr merge`.

The host must call the merge check from `.sandcastle/main.mts` before `gh pr merge` (exact patch in the issue #185 PR description).

### Measured wall time (green full run)

Measured from a green Sandcastle `ci-local` / gate summary on 2026-11-11 (commit `5195a7e`, warm caches):

| Job | Time |
|---|---|
| format | 1 s |
| lint | 2 s |
| test | 272 s |
| deny | 11 s |
| build-xtensa | 40 s |
| actionlint | 0 s |
| privacy | 13 s |
| secrets | 3 s |
| **Sequential total** | **about 342 s (about 6 min)** |

Cold runs are longer (Xtensa and cargo caches). The pre-push green cache avoids a second full run for the same SHA.
