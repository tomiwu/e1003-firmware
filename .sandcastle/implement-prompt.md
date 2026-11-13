# Context

You work on `{{PROJECT}}`, issue #{{ISSUE}}, branch `{{BRANCH}}`. Do only this issue.

The host writes the full issue (body and comments) to `.sandcastle/context/issue.json` (git-ignored). If the text below is cut, read that file.

<!-- inline-start: .sandcastle/context/issue.json -->
!`mkdir -p .sandcastle/context && printf '*\n' > .sandcastle/context/.gitignore && gh issue view {{ISSUE}} --json number,title,body,comments --jq '{number, title, body, comments: [.comments[].body]}' > .sandcastle/context/issue.json && head -c 15000 .sandcastle/context/issue.json && echo && echo "[Full issue: .sandcastle/context/issue.json ($(wc -c < .sandcastle/context/issue.json) bytes).]"`
<!-- inline-end -->

## Recent commits

!`git log --oneline -10`

# Task

1. Read the issue and its acceptance criteria. Read only the `docs/PRD.md` sections that the issue names (search the heading). Read `standards/rust.md`.
2. Read the source files and the tests that the change touches.
3. Use Red-Green-Refactor: a failing test first, then the code.
4. Run `scripts/precommit.sh` (the command in `.sandcastle/checks.json`). Fix all failures.
5. Make one commit. Start the message with `RALPH: #{{ISSUE}}`. Write the task, the key decisions and the files changed.

## Verification section (required in the commit message)

End the commit message with `## Verification`:

- (a) Automated test: the exact command, and a fenced block with the last lines of its real output (copy them, do not write them).
- (b) Show on the device: for UI, an e1003-sim tap or fixture, or the test-pattern build (#72) in a device-queue slot; for other features, the test that shows the behaviour.
- (c) Photo: via the device queue (the coordinator takes the photo).
- Performance issue: a before/after table with the measured numbers for each step, and the command that measured them.

# Facts that the code does not show

- The sandbox has the Rust host toolchain only. After your commit the host runs an xtensa `cargo check` of `fw/e1003-fw`. Keep exhaustive `match` and feature-gated code correct for the firmware target too.
- The host pushes, opens the PR and runs the merge gate. You only commit.
- Never flash or connect to a device. Do not use the local network. Tests use fakes and invented data, never real names.
- Do not edit `docs/PRD.md`, `.sandcastle/`, `.claude/` or `.github/`.
- If you cannot continue, write the reason with `gh issue comment {{ISSUE}}`.

When you are done, output:

<promise>COMPLETE</promise>
