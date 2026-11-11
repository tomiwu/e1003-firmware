# Task

You work on `{{PROJECT}}`, issue #{{ISSUE}}, branch `{{BRANCH}}`. The checks failed (local checks or GitHub Actions CI). Fix the code so that all checks pass. The CI workflow is `.github/workflows/ci.yml`. Do not skip a CI step when a file is missing.

## Check output

<!-- inline-start: the check output of the checks in .sandcastle/checks.json (run them again for the full log) -->
```
{{CHECK_LOG}}
```
<!-- inline-end -->

# Rules

- Find the cause of each failure. Fix the cause. Do not remove or weaken tests to make them pass.
- If a unit has a CRAP score at or above the limit, make the function smaller or add tests to increase coverage.
- If the format check fails, run the formatter. Do not format files by hand.
- Do not add a file to a lint allow list to pass a check.
- Follow `docs/PRD.md`, `.sandcastle/CODING_STANDARDS.md` and `standards/` for the project language.
- Run all commands in `.sandcastle/checks.json`.
- Make one commit. Start the message with `RALPH: #{{ISSUE}} fix`. Write it in English, in ASD-STE100 Simplified Technical English. If the branch has no `## Verification` section in a commit message yet, add one to this commit (automated test, how to show it on the device, photo via the device queue).
- Do not push. Do not open a PR. Do not close the issue.

When you are done, output:

<promise>COMPLETE</promise>
