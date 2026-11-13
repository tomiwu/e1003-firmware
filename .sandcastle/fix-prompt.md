# Task

You work on `{{PROJECT}}`, issue #{{ISSUE}}, branch `{{BRANCH}}`. A check failed. Fix the cause so that all checks pass.

## Check output

<!-- inline-start: the check output (run the check again for the full log) -->
```
{{CHECK_LOG}}
```
<!-- inline-end -->

# Rules

- Fix the cause. Do not remove or weaken a test. Do not add a file to a lint allow list.
- Format failure: run `cargo fmt --all`. Do not format by hand.
- CRAP score at or above the limit: make the function smaller or add tests.
- An early xtensa check failure comes from the host. The sandbox cannot build xtensa: read the error and fix the code.
- Run `scripts/precommit.sh`. Make one commit that starts with `RALPH: #{{ISSUE}} fix`, in English (ASD-STE100). If no commit has a `## Verification` section yet, add one with the command and its real output.
- The host pushes and merges. Do not edit `docs/PRD.md`, `.sandcastle/`, `.claude/` or `.github/`.

When you are done, output:

<promise>COMPLETE</promise>
