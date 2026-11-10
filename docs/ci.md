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
