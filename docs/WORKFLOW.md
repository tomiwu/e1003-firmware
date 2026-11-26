# Workflow

This is the process of crap4s, automations and e1003-calendar.

## 1. PRD first
- Write `docs/PRD.md` from `docs/PRD-template.md`.
- tomiwu reads and validates the PRD. Until then, the status line is `DRAFT`.

## 2. GitHub issues
- Run `scripts/create-labels.sh owner/repo` once.
- Issue #1 is the tracking issue (template `tracking`). It links the PRD.
- Each other issue is one vertical slice (template `slice`) or one spike (template `spike`).
- Each issue has: Goal, Scope, Acceptance criteria, a `priority: ...` label and, when necessary, `Blocked by #N`.
- Put CI gates first (format, lint, test, CRAP). Then the slices.
- All issues start with the label `needs-validation`.
- Issues that need a real device get the label `hardware`. The loop never takes them.

## 3. Validation
- tomiwu validates the issues.
- Only after his validation: remove `needs-validation` and add `Sandcastle` to the issues that are ready.
- Do not add `Sandcastle` before validation. Do not add it to `hardware` issues or to the tracking issue.

## 4. Sandcastle loop
- The loop runs on the local machine (the box), in Podman, with Claude Code as the agent.
- Never use Cursor cloud agents or other cloud agents for implementation.
- Order: highest `priority: ...` first, then the lowest issue number. An issue with an open `Blocked by #N` waits.
- Each iteration: implementer -> reviewer -> local checks (`.sandcastle/checks.json`) -> fixer (max 3 attempts) -> push -> PR -> CI -> squash-merge -> close issue.
- If CI fails, the CI fixer gets the failed job log and tries again.
- The loop stops when no issue is ready, or when an issue cannot pass. It writes a comment on that issue.
- Start: `LOOP_GH_PAT=<repo PAT> scripts/start-loop.sh <project> <repo-dir>` (flock + pidfile + pgrep). For this repo the box uses `/workspace/bin/e1003-firmware-start-loop.sh` (docs/PRD.md section 17). Log: `/workspace/<project>-loopN.log`. Each project has its own lock, PID file and log names, so loops of different projects do not mix.
- Dry run: `DRY_RUN=1 npm run sandcastle` prints the next issue and runs no agent.
- Issues that must change `.github/` can fail when the token has no Workflows permission. Skip them with `SKIP_ISSUES=12,14` and do them by hand.

## 5. CI gates
- Required jobs on main: `format`, `lint`, `test`, `crap`, `secrets`. Do not rename them.
- A missing file is a failure. Do not skip a step.
- `crap` fails when a unit has CRAP >= limit, and when it analyzed 0 units.
- `secrets` runs gitleaks on the full history and an optional deny-list from the `DENYLIST` secret.

## 6. Merge
- Auto-merge on green: the loop squash-merges only when all CI checks pass on an up-to-date branch.
- Commit and PR rules: see `AGENTS.md`.

## 7. Secrets
- Secrets are never in the repository, in fixtures, in logs or in issue text.
- Local secrets go in `.sandcastle/.env` (ignored by git) or in environment variables on the server.
- CI secrets go in GitHub Actions secrets.
- Real secret addresses or credentials are used only after tomiwu approves them.
