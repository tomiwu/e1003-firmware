# Context

You work on `{{PROJECT}}`. Read `docs/PRD.md` for the goal and the architecture.

## Your issue: #{{ISSUE}}

The host writes the full issue (body and all comments) to `.sandcastle/context/issue.json` in this worktree. Git ignores that directory. If the text below is cut, read the full issue from that file.

<!-- inline-start: .sandcastle/context/issue.json -->
!`mkdir -p .sandcastle/context && printf '*\n' > .sandcastle/context/.gitignore && gh issue view {{ISSUE}} --json number,title,body,comments --jq '{number, title, body, comments: [.comments[].body]}' > .sandcastle/context/issue.json && head -c 60000 .sandcastle/context/issue.json && echo && echo "[Full issue: .sandcastle/context/issue.json ($(wc -c < .sandcastle/context/issue.json) bytes).]"`
<!-- inline-end -->

## Recent commits

!`git log --oneline -10`

# Task

Implement issue #{{ISSUE}} on branch `{{BRANCH}}`. Do only this issue.

1. Read the issue. Read `docs/PRD.md`, `AGENTS.md`, `.sandcastle/CODING_STANDARDS.md` and the file in `standards/` for the project language. Follow them.
2. Read the source files and tests that exist.
3. Use Red-Green-Refactor. Write a failing test first. Then write the code that makes the test pass.
4. Run all commands in `.sandcastle/checks.json`. Fix all failures.
5. Make one git commit. Start the message with `RALPH: #{{ISSUE}}`. Write the task, the key decisions and the files changed. End the commit message with a `## Verification` section that has the three items below, filled in for this issue. The host copies the commit messages into the PR description.

# Rules

- Write all code, comments and commit messages in English. Use ASD-STE100 Simplified Technical English: short sentences, active voice, one instruction in each sentence.
- Do not push. Do not open a PR. Do not close the issue. The host does these steps after the checks pass.
- Do not edit `docs/PRD.md` or `.sandcastle/`. Do not commit `.sandcastle/context/`.
- Follow `AGENTS.md`. Do only issue #{{ISSUE}}. Do not work on an issue with the label `hardware` or `needs-validation`.
- Never flash, update or connect to a real device. Do not use the local network. Hardware steps belong to `hardware` issues.
- The host image has the Rust host toolchain only. The xtensa firmware build runs in the CI job `build-xtensa`. Keep the host checks green.
- `.github/workflows/ci.yml` exists. Extend it. Do not create a new workflow. Do not rename or remove the required jobs. Do not skip a step when a file is missing.
- Every unit must have a CRAP score less than the project limit. Keep functions small and tested.
- Tests do not use the network. Use fakes and fixtures with invented data.
- Every named feature must be verifiable. Put this section in the commit message (fill each item):

## Verification

- (a) Automated test: <name the test, fixture or snapshot>
- (b) Show on the device: for UI, an e1003-sim tap or fixture, or the test-pattern build (#72) in a device-queue slot; for other features, the host or firmware test that shows the behaviour, or a device-queue slot when it needs the panel
- (c) Photo: via the device queue (the coordinator takes the photo for later review)
- No secrets and no personal data in code, tests, fixtures, logs or commits. Use secret names only.
- Do not leave commented-out code or TODO comments.
- If you cannot continue, write a comment on the issue with `gh issue comment {{ISSUE}}`. Explain the problem.

When you are done, output:

<promise>COMPLETE</promise>
