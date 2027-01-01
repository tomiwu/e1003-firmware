// Sandcastle loop: implement -> review -> check -> PR -> merge.
// Generalized from the crap4s and automations loops.
//
// For each iteration, the host does these steps:
//   1. Select the open issue with the "Sandcastle" label that has no open
//      "Blocked by #N" issue. Take the highest priority label, then the lowest number.
//   2. Create a sandbox on the branch "sandcastle/issue-<N>-<time>".
//   3. Run the implementer agent, then the reviewer agent.
//   4. Run the checks from .sandcastle/checks.json in the sandbox.
//   5. If a check fails, run the fixer agent. Retry up to MAX_FIX_ATTEMPTS.
//   6. Push the branch, open a PR, run the merge gate, squash-merge, close the issue.
// Merge gate (Tomasz, 2026-11-10 07:18): GitHub Actions is skipped. The default gate
// (E1003_GATE=local) is `scripts/ci-local-gate.sh --update-pr N all` on the PR head,
// one PR at a time. Non-xtensa jobs run in the sandcastle:e1003-firmware image.
// build-xtensa runs on the host. A missing tool is an environment failure: no fixer.
// Rebase the PR branch on current origin/main first. Push with --force-with-lease only
// to that branch, never to main. Green: squash-merge, remove awaiting-ci, append a
// night-log line. Red: the fixer gets the ci-local output. Do not run the fixer when
// the failure is a missing tool on the host.
// E1003_GATE=github keeps the earlier merge rule a2 (GitHub check-runs, including the
// privacy exception and infrastructure billing failure R12). Do not read check-runs
// when the gate is local.
// A PR that is done but cannot merge stays open with the label "awaiting-ci". Its issue
// counts as in progress. The awaiting-ci sweep only updates a branch just before the
// gate (local rebase, or GitHub update-branch when the gate is github).
// Any open PR that is linked to an issue (closing reference or branch "issue-<N>-...")
// marks that issue as in progress, also when the PR is from another worker.
// An unlabelled open sandcastle/ PR is not in progress: workOn resumes it.
// Disk guard: do not start an issue or a ci-local run when / has less than 8 GiB free.
// Check before each iteration (and before each ci-local run). If the disk is low, log
// it and sleep 10 minutes. ci-local keeps its own disk guard (default 6 GiB).
// When no issue is free, the loop sleeps IDLE_MINUTES and checks again (and merges
// awaiting-ci PRs that became green).
// Every gh/git call retries on transient errors (EOF, 5xx, timeouts, network): 5 tries,
// backoff 10 s to 270 s.
// An error in one iteration does not stop the loop: the loop logs it, waits ERROR_MINUTES
// and continues.
// Agents run on the local machine only. Never use Cursor cloud agents or other cloud agents.
// Agent chain (tomiwu, 2026-11-09): Claude Code first. When Claude stalls (usage limit or
// error), change to the local Cursor CLI with Composer 2.5, then with Grok. When all
// agents stall, pause PAUSE_MINUTES and start again with Claude Code, max MAX_PAUSES times.
// Prompt size (2026-11-11, #143): the Cursor CLI takes the prompt in argv (Sandcastle max 120 KiB).
// The prompt files write large context to `.sandcastle/context/` in the worktree (git-ignored) and
// inline a capped part. Every agent provider goes through guardPrompt() (prompt-fit.mts), which trims
// inline blocks so that the final prompt is at most E1003_PROMPT_MAX_BYTES (default 100000).
// The loop copies the prompt files to PROMPT_DIR at start, so a later `git checkout main` does not
// change the prompts of this run. Self-test: `npx tsx .sandcastle/prompt-size-test.mts`.
// Loop policy (tomiwu 2026-11-13, review of the Lydia Hallie talk; helpers in loop-policy.mts):
// - A Claude limit skips the other Claude models (one shared limit). The loop parses the reset
//   time ("resets 6:30pm (UTC)"), goes back to Claude after it, and pauses until it on the wall clock.
// - Claude Code reads the committed .claude/settings.json: permissions.deny (push, merge, PRD,
//   .sandcastle/, .github/, .claude/, .env) and a Stop hook. The hook is active only when
//   LOOP_STOP_GATE=1 (set by this loop): it returns exit 2 until there is a commit, the tree is
//   clean, a ## Verification section exists, and fmt/clippy/tests of the changed crates pass.
// - After the implementer, the host runs an early xtensa `cargo check` (before the reviewer).
// - Effort per phase (EFFORT_<PHASE>), REVIEW_MODEL for the reviewer (default claude-opus-5-5).
// - Status file STATUS_FILE (JSON: state, phase, model, issue, startedAt, lastOutputAt). MODEL_FILE stays.
//   state: running | idle | paused (agent limit wait) | stopped | done. lastOutputAt is always an ISO time.
// Loop events (blueprint v0.2 A5.1, #325, helpers in loop-events.mts): POST to LOOP_WEBHOOK_URL with
//   `Authorization: Bearer LOOP_WEBHOOK_KEY` (env or .sandcastle/.env) for pr_opened, ci_failed (one time per
//   PR and reason kind), loop_idle (one time per idle streak), loop_crashed and done. Never stops the loop.
//
// Usage:
//   MAX_ITERATIONS=10 npx tsx .sandcastle/main.mts
//   DRY_RUN=1 npx tsx .sandcastle/main.mts      (print the next issue, run no agent)
//   SKIP_ISSUES=12,14 npx tsx .sandcastle/main.mts
//   E1003_GATE=local|github npx tsx .sandcastle/main.mts  (default local)
//   VERDICT_PR=<url> npx tsx .sandcastle/main.mts  (print the merge verdict of one PR, change nothing)
//   VERDICT_PR=<url> VERDICT_EXPECT=merge npx tsx .sandcastle/main.mts  (exit 1 if the verdict differs)
//   VERDICT_TEST=1 npx tsx .sandcastle/main.mts  (unit tests for the verdict helpers, no network)

import * as sandcastle from "@ai-hero/sandcastle";
import { podman } from "@ai-hero/sandcastle/sandboxes/podman";
import { spawnSync } from "node:child_process";
import { appendFileSync, copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, statfsSync, statSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { bytes, cutBytes, fitPrompt, guardPrompt, PROMPT_MAX_BYTES } from "./prompt-fit.mts";
import {
  agentBeforePhase, CLAUDE_LIMIT, effortFor, isClaudeLabel, limitWait, modelOfLabel, nextAgentAfterStall,
  phaseOfName, sleepUntil, writeStatus,
} from "./loop-policy.mts";
import { type CiFailKind, eventBody, IdleEdge, type LoopEvent, OnceSet, postEvent, readEnvFile, webhookConfig } from "./loop-events.mts";

const MAX_ITERATIONS = Number(process.env.MAX_ITERATIONS ?? "10");
const MAX_FIX_ATTEMPTS = Number(process.env.MAX_FIX_ATTEMPTS ?? "3");
const CLAUDE_MODEL = process.env.CLAUDE_MODEL ?? "claude-sonnet-5-5";
// Second Claude model of the chain (for example opus when CLAUDE_MODEL is claude-fable-5-2). Empty: no second Claude agent.
const CLAUDE_FALLBACK_MODEL = process.env.CLAUDE_FALLBACK_MODEL ?? "";
const COMPOSER_MODEL = process.env.COMPOSER_MODEL ?? "composer-2.5";
const GROK_MODEL = process.env.GROK_MODEL ?? "cursor-grok-4.5-high";
const PAUSE_MINUTES = Number(process.env.PAUSE_MINUTES ?? "30");
const MAX_PAUSES = Number(process.env.MAX_PAUSES ?? "12");
const IMAGE = process.env.SANDCASTLE_IMAGE ?? "sandcastle:e1003-firmware";
// UI spec v6 of the bot Ocena UI Kalendarza, read-only in the sandbox at /home/agent/ui-spec-v6. Never copied into the repo.
const UI_SPEC = process.env.UI_SPEC_DIR ?? "/workspace/ui-review/widgets-v6";
const MOUNTS = existsSync(UI_SPEC) ? [{ hostPath: UI_SPEC, sandboxPath: "/home/agent/ui-spec-v6", readonly: true }] : [];
const IDLE_MINUTES = Number(process.env.IDLE_MINUTES ?? "15");
const MAX_IDLE = Number(process.env.MAX_IDLE ?? "32");
const ERROR_MINUTES = Number(process.env.ERROR_MINUTES ?? "10");
const MAX_ERRORS = Number(process.env.MAX_ERRORS ?? "36");
const NAMES_FILE = process.env.PRIVACY_NAMES_FILE ?? "/workspace/.secrets/e1003-privacy-names.txt";
const MODEL_FILE = process.env.MODEL_FILE ?? "/tmp/e1003-firmware-loop.model";
// JSON status (phase, model, issue, startedAt, lastOutputAt). MODEL_FILE keeps its one-line format for old scripts.
const STATUS_FILE = process.env.STATUS_FILE ?? "/tmp/e1003-firmware-loop.status.json";
// Reviewer model (tomiwu 2026-11-13: next work on Opus 5.5). Used while the chain is on a Claude agent.
const REVIEW_MODEL = process.env.REVIEW_MODEL ?? "claude-opus-5-5";
// Early xtensa check after the implementer (host ESP toolchain). E1003_XTENSA_EARLY=0 disables it.
const XTENSA_EARLY = process.env.E1003_XTENSA_EARLY !== "0";
const XTENSA_FIX_ATTEMPTS = Number(process.env.XTENSA_FIX_ATTEMPTS ?? "2");
const LIMIT_MAX_HOURS = Number(process.env.LIMIT_MAX_HOURS ?? "6");
// Merge gate: local ci-local (default) or GitHub check-runs.
const GATE = process.env.E1003_GATE === "github" ? "github" : "local";
const LOOP_MIN_FREE_GIB = Number(process.env.E1003_LOOP_MIN_FREE_GIB ?? "8");
const DISK_SLEEP_MINUTES = Number(process.env.E1003_DISK_SLEEP_MINUTES ?? "10");
const NIGHT_LOG = process.env.E1003_NIGHT_LOG ?? "/workspace/contracts/night-log.md";
const CI_LOCAL_SCRIPT = process.env.E1003_CI_LOCAL ?? "scripts/ci-local-gate.sh";
const CARGO_TARGET_DIR_DEFAULT = "/workspace/e1003-ci-local-target";
const EMBUILD_SRC = "/workspace/e1003-firmware/fw/e1003-fw/.embuild";

// Project-specific settings. Edit .sandcastle/checks.json, not this file.
interface Config { setup: string; checks: [string, string][] }
const CONFIG: Config = JSON.parse(readFileSync(".sandcastle/checks.json", "utf8"));
const CHECK_NAMES = CONFIG.checks.map(([, cmd]) => `\`${cmd}\``).join(", ");

// An error that must stop the loop (all agents stalled too many times).
class FatalError extends Error {}

type RunOptions = Omit<Parameters<sandcastle.Sandbox["run"]>[0], "agent">;

// Per-phase options for Claude Code: effort, and the env that turns on the Stop hook gate.
interface PhaseOpts { effort: ReturnType<typeof effortFor>; env: Record<string, string> }
const claude = (model: string) => (o?: PhaseOpts) =>
  guardPrompt(sandcastle.claudeCode(model, o ? { effort: o.effort, env: o.env } : undefined), model);
const cursorCli = (model: string) => () => guardPrompt(sandcastle.cursor(model), model);
// Every provider goes through the prompt size guard (the Cursor CLI takes the prompt in argv).
type Provider = ReturnType<typeof sandcastle.cursor>;
const AGENTS: { label: string; make: (o?: PhaseOpts) => Provider }[] = [
  { label: `Claude Code (${CLAUDE_MODEL})`, make: claude(CLAUDE_MODEL) },
  ...(CLAUDE_FALLBACK_MODEL && CLAUDE_FALLBACK_MODEL !== CLAUDE_MODEL
    ? [{ label: `Claude Code (${CLAUDE_FALLBACK_MODEL})`, make: claude(CLAUDE_FALLBACK_MODEL) }]
    : []),
  { label: `Cursor CLI (${COMPOSER_MODEL})`, make: cursorCli(COMPOSER_MODEL) },
  { label: `Cursor CLI (${GROK_MODEL})`, make: cursorCli(GROK_MODEL) },
];
const LABELS = AGENTS.map((a) => a.label);

// Copy the prompt files once at start. The loop runs `git checkout main` and rebases PR branches in this
// directory; the prompts of this run must not change with the checked-out branch.
const PROMPT_DIR = process.env.PROMPT_DIR ?? join(tmpdir(), `e1003-firmware-prompts-${process.pid}`);
function snapshotPrompts(): Record<"implement" | "review" | "fix", string> {
  if (!process.env.VERDICT_TEST && !process.env.DRY_RUN && !process.env.VERDICT_PR) {
    mkdirSync(PROMPT_DIR, { recursive: true, mode: 0o700 });
    for (const n of ["implement", "review", "fix"]) copyFileSync(`.sandcastle/${n}-prompt.md`, join(PROMPT_DIR, `${n}-prompt.md`));
    return { implement: join(PROMPT_DIR, "implement-prompt.md"), review: join(PROMPT_DIR, "review-prompt.md"), fix: join(PROMPT_DIR, "fix-prompt.md") };
  }
  return { implement: "./.sandcastle/implement-prompt.md", review: "./.sandcastle/review-prompt.md", fix: "./.sandcastle/fix-prompt.md" };
}
const PROMPTS = snapshotPrompts();
let agentIndex = 0;
// Wall-clock sleep: a suspended box does not extend the wait (2026-11-13, pause from 09:32 to 11:36).
const sleep = (ms: number) => sleepUntil(Date.now() + ms);
let pauses = 0;
// Epoch ms when the shared Claude limit resets (undefined: no known limit).
let claudeResetAt: number | undefined;
let currentIssue: number | null = null;
// Text that shows that the agent stalled: usage limit, credits, auth or model errors.
const STALL = /usage limit|rate limit|limit reached|hit your limit|quota|credit balance|out of (fast )?requests|insufficient|overloaded|api key is invalid|authentication required|not logged in|cannot use this model|named models unavailable|issue with the selected model|model .{0,40}(not found|does not exist)/i;

let loopStatus = { phase: "start", startedAt: new Date().toISOString(), lastOutputAt: null as string | null, note: "" };
type LoopState = "running" | "idle" | "paused" | "stopped" | "done";
let loopState: LoopState = "running";
function saveStatus(): void {
  const label = AGENTS[agentIndex].label;
  // lastOutputAt: the newest agent log time, else the start of the current phase (never null, for the loop-health routine).
  const lastOutputAt = loopStatus.lastOutputAt ?? loopStatus.startedAt;
  writeStatus(STATUS_FILE, { ...loopStatus, lastOutputAt, state: loopState, model: modelOfLabel(label), agent: label, issue: currentIssue, pid: process.pid });
}
function setState(state: LoopState): void {
  loopState = state;
  saveStatus();
}

// Loop events webhook (A5.1). Undefined config: no POST.
const WEBHOOK = webhookConfig(process.env, readEnvFile(".sandcastle/.env"));
const idleEdge = new IdleEdge();
const ciFailOnce = new OnceSet();
function emit(event: LoopEvent, ref: { issue?: number | null; pr?: number | null } = {}): Promise<boolean> {
  return postEvent(WEBHOOK, eventBody(process.env.PROJECT ?? "e1003-firmware", event, ref, Date.now()));
}
async function ciFailed(url: string, issue: number, kind: CiFailKind): Promise<void> {
  const pr = prNumberOf(url);
  if (ciFailOnce.first(`${pr}:${kind}`)) await emit("ci_failed", { issue, pr });
}

// MODEL_FILE keeps the old one-line format (read by /workspace/bin/e1003-firmware-*.sh and the coordinator).
function setAgent(index: number, reason: string) {
  agentIndex = index;
  const line = `${new Date().toISOString()} ${AGENTS[agentIndex].label} (${reason})`;
  console.log(`Agent: ${line}`);
  writeFileSync(MODEL_FILE, `${line}\n`);
  saveStatus();
}

function newestLog(name?: string): string | undefined {
  try {
    const dir = ".sandcastle/logs";
    return readdirSync(dir).filter((f) => name && f.endsWith(`-${name}.log`))
      .map((f) => join(dir, f)).sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)[0];
  } catch {
    return undefined;
  }
}

// The last 4000 characters of the newest agent log of a phase ("" when there is no log).
function logTail(name?: string): string {
  const file = newestLog(name);
  try { return file ? readFileSync(file, "utf8").slice(-4000) : ""; } catch { return ""; }
}

// Options for one phase: effort, and the Stop hook gate env (Claude Code only).
function phaseOpts(name: string, baseSha: string, checkLog: string): PhaseOpts {
  return {
    effort: effortFor(phaseOfName(name, checkLog)),
    env: { LOOP_STOP_GATE: "1", LOOP_PHASE: name, LOOP_BASE_SHA: baseSha },
  };
}

// The agent for a phase. The reviewer uses REVIEW_MODEL while the chain is on a Claude agent.
function agentFor(name: string, o: PhaseOpts) {
  const a = AGENTS[agentIndex];
  if (name === "reviewer" && isClaudeLabel(a.label) && REVIEW_MODEL) return { label: `Claude Code (${REVIEW_MODEL})`, provider: claude(REVIEW_MODEL)(o) };
  return { label: a.label, provider: a.make(o) };
}

// Run one agent phase. On a stall, change to the next agent of the chain and run the phase again.
// A Claude limit skips the other Claude agents; after the parsed reset time the chain goes back to Claude.
async function runPhase(sandbox: sandcastle.Sandbox, options: RunOptions & { checkLog?: string }) {
  const { checkLog = "", ...runOptions } = options;
  const baseSha = (await sandbox.exec("git rev-parse HEAD")).stdout.trim();
  for (;;) {
    const back = agentBeforePhase(LABELS, agentIndex, claudeResetAt, Date.now());
    if (back !== agentIndex) { setAgent(back, "Claude limit reset"); claudeResetAt = undefined; }
    const o = phaseOpts(options.name ?? "phase", baseSha, checkLog);
    const { label, provider } = agentFor(options.name ?? "", o);
    loopStatus = { phase: options.name ?? "phase", startedAt: new Date().toISOString(), lastOutputAt: null, note: `${label}, effort ${o.effort}` };
    saveStatus();
    const beat = setInterval(() => {
      const f = newestLog(options.name);
      try { if (f) { loopStatus.lastOutputAt = new Date(statSync(f).mtimeMs).toISOString(); saveStatus(); } } catch { /* the next beat retries */ }
    }, 30_000);
    let failure = "";
    try {
      const result = await sandbox.run({ idleTimeoutSeconds: 1800, ...runOptions, agent: provider });
      const tail = logTail(options.name);
      if (result.commits.length || !STALL.test(tail)) return result;
      failure = `stall text in the agent log: ${tail.match(new RegExp(`.{0,80}(?:${STALL.source}).{0,120}`, "i"))?.[0] ?? ""}`;
    } catch (error) {
      failure = `${error} ${logTail(options.name).slice(-600)}`;
    } finally {
      clearInterval(beat);
    }
    console.log(`${label} stalled in ${options.name}: ${failure.slice(0, 300)}`);
    if (isClaudeLabel(AGENTS[agentIndex].label) && CLAUDE_LIMIT.test(failure)) {
      const w = limitWait(failure, Date.now(), PAUSE_MINUTES, LIMIT_MAX_HOURS);
      claudeResetAt = w.untilMs;
      console.log(`Claude limit: ${w.reason}. Back to Claude after ${new Date(w.untilMs).toISOString()}.`);
    }
    const next = nextAgentAfterStall(LABELS, agentIndex, failure);
    if (next >= 0) { setAgent(next, `fallback after: ${failure.slice(0, 120)}`); continue; }
    if (pauses >= MAX_PAUSES) throw new FatalError(`All agents stalled ${MAX_PAUSES + 1} times. Last error: ${failure.slice(0, 300)}`);
    pauses++;
    const until = claudeResetAt && claudeResetAt > Date.now() ? claudeResetAt : Date.now() + PAUSE_MINUTES * 60_000;
    console.log(`All agents stalled. Pause until ${new Date(until).toISOString()} on the wall clock (pause ${pauses}/${MAX_PAUSES}).`);
    loopStatus = { ...loopStatus, phase: "pause", note: `until ${new Date(until).toISOString()}` };
    setState("paused");
    await sleepUntil(until);
    loopState = "running";
    claudeResetAt = undefined;
    setAgent(0, "retry after pause");
  }
}

const LABEL = "Sandcastle";
const AWAITING = "awaiting-ci";
const PRIVACY_HIT = "privacy-hit";
const NO_PRIVACY_CI = "merged-without-privacy-ci";
const PRIVACY_JOB = "privacy";
// Issues to skip, for example issues that must change .github/ (GH_TOKEN has no Workflows permission).
// The loop also adds issues here that cannot pass the checks in this run.
const SKIP = new Set((process.env.SKIP_ISSUES ?? "").split(",").filter(Boolean).map(Number));

const hooks = {
  sandbox: {
    onSandboxReady: [
      { command: `${CONFIG.setup} || true` },
    ],
  },
};

// ---------- Process calls with retry ----------

// Text that shows a transient error of git, gh or the network.
const TRANSIENT = /unexpected EOF|\bEOF\b|HTTP\/?[\d.]* 5\d\d|\bHTTP 5\d\d\b|\b50[0-4]\b|bad gateway|service unavailable|gateway time-?out|internal server error|something went wrong|timed? ?out|timeout|ETIMEDOUT|ECONNRESET|ECONNREFUSED|EAI_AGAIN|ENOTFOUND|EPIPE|connection (reset|refused|closed)|could not resolve|network is unreachable|tls handshake|remote end hung up|early EOF|RPC failed|could not read from remote|secondary rate limit|HTTP 429/i;
const BACKOFF_SECONDS = [10, 30, 90, 270];
const TRIES = 5;

function sleepSync(ms: number) {
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
}

interface Out { status: number; stdout: string; stderr: string }

// Run a command. Retry on a transient error. Never throws. The caller reads `status`.
function run(cmd: string, args: string[], env: NodeJS.ProcessEnv = process.env): Out {
  for (let attempt = 1; ; attempt++) {
    const r = spawnSync(cmd, args, {
      encoding: "utf8", env, maxBuffer: 64 * 1024 * 1024, stdio: ["ignore", "pipe", "pipe"], timeout: 10 * 60_000,
    });
    const out: Out = {
      status: r.status ?? 1, stdout: r.stdout ?? "",
      stderr: `${r.stderr ?? ""}${r.error ? ` ${r.error.message}` : ""}${r.signal ? ` (signal ${r.signal})` : ""}`,
    };
    const transient = out.status !== 0 && (r.signal !== null || TRANSIENT.test(out.stderr));
    if (!transient || attempt >= TRIES) {
      if (transient) console.log(`Transient error in ${cmd} ${args.slice(0, 2).join(" ")}: no success after ${TRIES} tries.`);
      return out;
    }
    const wait = BACKOFF_SECONDS[Math.min(attempt - 1, BACKOFF_SECONDS.length - 1)];
    console.log(`Transient error in ${cmd} ${args.slice(0, 2).join(" ")} (try ${attempt}/${TRIES}): ${out.stderr.trim().slice(0, 200)}. Retry in ${wait} s.`);
    sleepSync(wait * 1000);
  }
}

// Run a command and return its stdout. Throw after the retries fail. The main loop catches the error.
function sh(cmd: string, args: string[], env: NodeJS.ProcessEnv = process.env): string {
  const r = run(cmd, args, env);
  if (r.stderr.trim()) process.stderr.write(r.stderr.endsWith("\n") ? r.stderr : `${r.stderr}\n`);
  if (r.status !== 0) throw new Error(`Command failed (status ${r.status}): ${cmd} ${args.slice(0, 3).join(" ")}`);
  return r.stdout.trim();
}

// The project token cannot read GitHub Actions. Read runs and checks with the default gh login of the box.
const RUN_ENV = Object.fromEntries(Object.entries(process.env).filter(([k]) => k !== "GH_TOKEN" && k !== "GITHUB_TOKEN"));
const REPO = process.env.REPO ?? "tomiwu/e1003-firmware";
function ghRun(args: string[]): Out {
  return run("gh", [...args, "-R", REPO], RUN_ENV);
}

interface Issue { number: number; title: string; body: string; labels: { name: string }[] }
interface Pr { url: string; number: number; headRefName: string; labels: { name: string }[]; closingIssuesReferences?: { number: number }[] }

// Priority from labels. An issue without a priority label is medium.
const PRIORITY: Record<string, number> = {
  "priority: critical": 0, "priority: high": 1, "priority: medium": 2, "priority: low": 3,
};
function priority(issue: Issue): number {
  const values = issue.labels.map((l) => PRIORITY[l.name]).filter((v) => v !== undefined);
  return values.length ? Math.min(...values) : PRIORITY["priority: medium"];
}

function openPrs(): Pr[] {
  return JSON.parse(sh("gh", ["pr", "list", "--state", "open", "--limit", "100", "--json", "url,number,headRefName,labels,closingIssuesReferences"]));
}
const hasLabel = (p: { labels: { name: string }[] }, name: string) => p.labels.some((l) => l.name === name);
const issueOfBranch = (branch: string) => Number(branch.match(/^sandcastle\/issue-(\d+)-/)?.[1] ?? 0);
// The issues of an open PR: its closing references and the number in a branch "issue-<N>-..." (also from other workers).
const issuesOfPr = (p: Pr): number[] => [
  ...(p.closingIssuesReferences ?? []).map((r) => r.number),
  Number(p.headRefName.match(/(?:^|\/)issue-(\d+)-/)?.[1] ?? 0),
].filter(Boolean);

// Issue numbers listed in "Blocked by #N" lines (one number per token, also "Blocked by #10, #14").
function blockersOf(body: string): number[] {
  return [...body.matchAll(/Blocked by\s+((?:#\d+[\s,and]*)+)/gi)]
    .flatMap((m) => [...m[1].matchAll(/#(\d+)/g)].map((n) => Number(n[1])));
}

// #97: the merge time of each issue that this run merged.
const mergedAt = new Map<number, number>();

interface IssueEvent { event: string; created_at: string }

// True when the issue was reopened after the loop merged it (then the loop must take it again).
function reopenedAfterMerge(events: IssueEvent[], mergedAtMs: number): boolean {
  return events.some((e) => e.event === "reopened" && Date.parse(e.created_at) > mergedAtMs);
}

// Remove from `merged` every open issue that was reopened after its merge in this run.
// `merged` only hides a stale "open" list just after a merge.
function forgetReopened(merged: Set<number>, openNumbers: number[]): void {
  for (const n of openNumbers) {
    if (!merged.has(n)) continue;
    const res = run("gh", ["api", `repos/${REPO}/issues/${n}/events`, "--paginate", "--jq", "[.[] | {event, created_at}]"]);
    if (res.status !== 0) continue;
    let events: IssueEvent[] = [];
    try {
      events = res.stdout.trim().split("\n").filter(Boolean).flatMap((line) => JSON.parse(line) as IssueEvent[]);
    } catch { continue; }
    if (reopenedAfterMerge(events, mergedAt.get(n) ?? 0)) {
      merged.delete(n);
      mergedAt.delete(n);
      console.log(`Issue #${n} was reopened after its merge in this run. Take it again.`);
    }
  }
}

function nextIssue(merged: Set<number>): Issue | undefined {
  const open: Issue[] = JSON.parse(
    sh("gh", ["issue", "list", "--state", "open", "--label", LABEL, "--limit", "100", "--json", "number,title,body,labels"]),
  );
  forgetReopened(merged, open.map((i) => i.number));
  // A blocker is any open issue (also issues without the Sandcastle label, for example hardware issues).
  const allOpen: number[] = JSON.parse(sh("gh", ["issue", "list", "--state", "open", "--limit", "500", "--json", "number", "--jq", "[.[].number]"]));
  const openNumbers = new Set(allOpen.filter((n) => !merged.has(n)));
  // An issue with an open PR labelled awaiting-ci or privacy-hit is in progress. Do not take it again.
  // An open PR of another worker (not a sandcastle/ branch) also marks its issue as in progress.
  // An unlabelled open sandcastle/ PR is not in progress: workOn resumes it.
  const inProgress = new Set(openPrs()
    .filter((p) => hasLabel(p, AWAITING) || hasLabel(p, PRIVACY_HIT) || !p.headRefName.startsWith("sandcastle/"))
    .flatMap(issuesOfPr));
  const NEVER = new Set(["hardware", "needs-validation"]);
  const free = open.filter((i) => !merged.has(i.number) && !SKIP.has(i.number) && !inProgress.has(i.number)
    && !i.labels.some((l) => NEVER.has(l.name)));
  // Blockers must be closed. An open blocker with an unmerged PR also blocks: do not stack branches on unmerged PRs.
  const ready = free.filter((i) => blockersOf(i.body).every((b) => !openNumbers.has(b)));
  // Highest priority first, then lowest number. The loop reads the labels again before each iteration.
  ready.sort((a, b) => priority(a) - priority(b) || a.number - b.number);
  if (free.length && !ready.length) console.log("All free issues are blocked.");
  if (inProgress.size) console.log(`In progress (open PR, ${AWAITING} or ${PRIVACY_HIT}): ${[...inProgress].map((n) => `#${n}`).join(", ")}.`);
  // The issue list can be stale just after a merge. Check the state of the issue again.
  return ready.find((i) => sh("gh", ["issue", "view", String(i.number), "--json", "state", "--jq", ".state"]) === "OPEN");
}

// Collect the last lines of the log of each failed CI job of a PR (github gate only).
function failedCiLog(url: string): string {
  const sha = run("gh", ["pr", "view", url, "--json", "headRefOid", "--jq", ".headRefOid"]).stdout.trim();
  const ids = ghRun(["run", "list", "--commit", sha, "--json", "databaseId,conclusion", "--jq", '.[] | select(.conclusion == "failure") | .databaseId']).stdout.trim().split("\n").filter(Boolean);
  return ids.map((id) => {
    const raw = ghRun(["run", "view", id, "--log-failed"]).stdout;
    const clean = raw.replace(/\x1b\[[0-9;]*m/g, "").split("\n");
    return `## CI run ${id}\n${clean.slice(-150).join("\n")}`;
  }).join("\n");
}

const CHECKS = CONFIG.checks;
const PROJECT = process.env.PROJECT ?? process.cwd().split("/").pop() ?? "project";

async function runChecks(sandbox: sandcastle.Sandbox): Promise<{ ok: boolean; log: string }> {
  let log = "";
  for (const [name, cmd] of CHECKS) {
    const r = await sandbox.exec(`(${cmd}) > /tmp/check.log 2>&1; rc=$?; tail -n 150 /tmp/check.log; exit $rc`);
    log += `## ${name} (\`${cmd}\`)\n${r.stdout}\n`;
    if (r.exitCode !== 0) return { ok: false, log };
  }
  return { ok: true, log };
}

if (process.env.DRY_RUN && !process.env.VERDICT_TEST) {
  const issue = nextIssue(new Set());
  console.log(issue ? `Next issue: #${issue.number} ${issue.title}` : "No ready issue.");
  process.exit(0);
}

// ---------- Disk guard ----------

function freeGib(path = "/"): number {
  const s = statfsSync(path);
  return (Number(s.bavail) * Number(s.bsize)) / (1024 ** 3);
}

function diskIsLowAt(free: number, min = LOOP_MIN_FREE_GIB): boolean {
  return free < min;
}

function diskIsLow(): boolean {
  return diskIsLowAt(freeGib());
}

function logDiskWait(): void {
  console.log(`${new Date().toISOString()} Only ${freeGib().toFixed(3)} GiB free on /. Need ${LOOP_MIN_FREE_GIB} GiB. Sleep ${DISK_SLEEP_MINUTES} min.`);
}

// ---------- Merge rule: github check-runs or local ci-local ----------

// IGNORE_CHECKS: jobs to ignore (github gate). Default: none.
const IGNORE_CHECKS = new Set((process.env.IGNORE_CHECKS ?? "").split(",").filter(Boolean));

interface Check { name: string; bucket: string; link: string }
function checksOf(url: string): Check[] | undefined {
  // `gh pr checks` exits non-zero when a check fails or is pending. Read stdout only.
  const out = run("gh", ["pr", "checks", url, "--json", "name,bucket,link"], RUN_ENV).stdout;
  try { return (JSON.parse(out || "[]") as Check[]).filter((c) => !IGNORE_CHECKS.has(c.name)); } catch { return undefined; }
}

// The exact text that scripts/privacy-scan.sh prints when the names list is missing.
const MISSING_NAMES = /^PRIVACY: warning: no family name list \([^()]*\)\. Name check skipped\.$/;
const PRIVACY_STEP = "Run scripts/privacy-scan.sh";

// True only if the privacy job failed for one reason: the secret E1003_PRIVACY_NAMES is missing.
// Any other failure (a pattern hit, gitleaks, a fixture marker, another step) returns false.
function privacyFailedOnlyForMissingSecret(link: string): { ok: boolean; why: string } {
  const job = link.match(/\/job\/(\d+)/)?.[1];
  if (!job) return { ok: false, why: "no job id in the check link" };
  const r = ghRun(["run", "view", "--job", job, "--log-failed"]);
  if (r.status !== 0 || !r.stdout.trim()) return { ok: false, why: "cannot read the privacy job log" };
  const rows = r.stdout.replace(/\x1b\[[0-9;]*m/g, "").split("\n").filter((l) => l.trim());
  const parts = rows.map((l) => l.split("\t"));
  if (parts.some((p) => p.length < 3 || !p[1].startsWith(PRIVACY_STEP))) return { ok: false, why: "a different step failed" };
  const text = parts.map((p) => p.slice(2).join("\t").replace(/^\uFEFF?\d{4}-\d\d-\d\dT[\d:.]+Z ?/, "").trimEnd());
  const privacyLines = text.filter((t) => t.includes("PRIVACY:"));
  const errors = text.filter((t) => t.includes("##[error]"));
  if (privacyLines.length !== 1 || !MISSING_NAMES.test(privacyLines[0])) return { ok: false, why: `privacy scan reported ${privacyLines.length} finding line(s), not only the missing names list` };
  if (!text.some((t) => /^\s*E1003_PRIVACY_NAMES:\s*$/.test(t))) return { ok: false, why: "the log does not show an empty E1003_PRIVACY_NAMES" };
  if (errors.length !== 1 || !errors[0].includes("Process completed with exit code 1.")) return { ok: false, why: "unexpected error lines in the privacy job log" };
  return { ok: true, why: "the privacy job failed only because E1003_PRIVACY_NAMES is missing" };
}

// Local names check on the host (never in the agent container). Scan the added lines of the PR diff,
// case-insensitive, whole words. Never print a name. Returns undefined when the check cannot run.
function localNameHits(url: string): { hits: number; files: string[] } | undefined {
  let names: string[];
  try {
    names = readFileSync(NAMES_FILE, "utf8").split("\n").map((l) => l.trim()).filter((l) => l && !l.startsWith("#"));
  } catch { return undefined; }
  if (!names.length) return undefined;
  const r = run("gh", ["pr", "diff", url]);
  if (r.status !== 0) return undefined;
  const esc = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const rx = new RegExp(`(?<![\\p{L}\\p{N}_])(?:${names.map(esc).join("|")})(?![\\p{L}\\p{N}_])`, "iu");
  let file = "";
  let hits = 0;
  const files = new Set<string>();
  for (const line of r.stdout.split("\n")) {
    if (line.startsWith("+++ ")) { file = line.replace(/^\+\+\+ (b\/)?/, ""); continue; }
    if (line.startsWith("+") && rx.test(line.slice(1))) { hits++; files.add(file); }
  }
  return { hits, files: [...files] };
}

// ---------- Infrastructure CI failure (R12, github gate only) ----------

// Real signal, read from run 42741074818 (PR #67, 2026-11-10 03:12 Europe/Warsaw): every job has conclusion
// "failure", 0 steps, runner_id 0, runner_name "", and a check-run annotation (level "failure") with this message:
// "The job was not started because recent account payments have failed or your spending limit needs to be increased. ..."
const INFRA_TEXT = /job was not started|payments have failed|spending limit|billing/i;
const infraCache = new Map<string, { infra: boolean; why: string }>();

// True when one failed CI job never started because of GitHub infrastructure (billing), not because of the code.
function jobIsInfraFailure(link: string): { infra: boolean; why: string } {
  const job = link.match(/\/job\/(\d+)/)?.[1];
  if (!job) return { infra: false, why: "no job id in the check link" };
  const cached = infraCache.get(job);
  if (cached) return cached;
  const j = run("gh", ["api", `repos/${REPO}/actions/jobs/${job}`, "--jq", "{steps: (.steps | length), runner: (.runner_id // 0), name: (.runner_name // \"\")}"], RUN_ENV);
  let res: { infra: boolean; why: string };
  if (j.status !== 0) {
    res = { infra: false, why: `cannot read job ${job}` };
  } else {
    const info = JSON.parse(j.stdout) as { steps: number; runner: number; name: string };
    const notStarted = info.steps === 0 && !info.runner && !info.name;
    const a = run("gh", ["api", `repos/${REPO}/check-runs/${job}/annotations`, "--jq", '[.[] | select(.annotation_level == "failure") | .message]'], RUN_ENV);
    const messages: string[] = a.status === 0 ? JSON.parse(a.stdout || "[]") : [];
    const billing = messages.some((m) => INFRA_TEXT.test(m));
    if (notStarted && billing) res = { infra: true, why: `job ${job}: 0 steps, no runner, annotation "The job was not started ... payments ... spending limit"` };
    else if (notStarted && a.status !== 0) res = { infra: true, why: `job ${job}: 0 steps, no runner (annotations not readable)` };
    else res = { infra: false, why: `job ${job}: steps ${info.steps}, runner ${info.runner ? "yes" : "no"}, billing annotation ${billing ? "yes" : "no"}` };
  }
  infraCache.set(job, res);
  return res;
}

// After the loop sees an infrastructure failure, it merges nothing in this run under the github gate (R12).
let ciBlocked = false;

type Verdict = "none" | "pending" | "failure" | "infra-failure" | "env-failure" | "merge" | "merge-without-privacy" | "privacy-blocked" | "privacy-hit";
interface VerdictResult { v: Verdict; why: string; sha: string }
interface CiLocalResult { ok: boolean; status: number; sha: string; log: string }

// Pure helper: github verdict from already-read checks (used by tests and githubVerdict).
function githubVerdictFromChecks(
  sha: string,
  checks: Check[] | undefined,
  infraOf: (c: Check) => { infra: boolean; why: string } = () => ({ infra: false, why: "" }),
  privacyOf: (c: Check) => { ok: boolean; why: string } = () => ({ ok: false, why: "no privacy probe" }),
  names?: { hits: number; files: string[] },
): VerdictResult {
  if (!checks || !sha) return { v: "pending", why: "cannot read the checks", sha };
  if (!checks.length) return { v: "none", why: "no checks", sha };
  const bad = (c: Check) => c.bucket === "fail" || c.bucket === "cancel";
  const allBad = checks.filter(bad);
  if (allBad.length) {
    const infra = allBad.map((c) => infraOf(c));
    if (infra.every((r) => r.infra)) {
      ciBlocked = true;
      return { v: "infra-failure", why: `CI did not run: ${allBad.length} failed job(s) never started (${infra[0].why})`, sha };
    }
  }
  const others = checks.filter((c) => c.name !== PRIVACY_JOB);
  const privacy = checks.filter((c) => c.name === PRIVACY_JOB);
  const failed = others.filter(bad).map((c) => c.name);
  if (failed.length) return { v: "failure", why: `failed: ${failed.join(", ")}`, sha };
  if (checks.some((c) => c.bucket === "pending")) return { v: "pending", why: "checks are pending", sha };
  if (!privacy.length && !IGNORE_CHECKS.has(PRIVACY_JOB)) return { v: "privacy-blocked", why: "no privacy check on the PR", sha };
  if (privacy.every((c) => c.bucket === "pass")) return { v: "merge", why: "all checks are green", sha };
  for (const c of privacy) {
    if (!bad(c)) return { v: "privacy-blocked", why: `privacy check state is ${c.bucket}`, sha };
    const p = privacyOf(c);
    if (!p.ok) return { v: "privacy-blocked", why: p.why, sha };
  }
  if (!names) return { v: "privacy-blocked", why: "the local names check cannot run", sha };
  if (names.hits) return { v: "privacy-hit", why: `the local names check found ${names.hits} hit(s) in: ${names.files.join(", ")}`, sha };
  return { v: "merge-without-privacy", why: "all checks except privacy are green; privacy failed only because E1003_PRIVACY_NAMES is missing; the local names check found 0 hits", sha };
}

function githubVerdict(url: string): VerdictResult {
  const sha = run("gh", ["pr", "view", url, "--json", "headRefOid", "--jq", ".headRefOid"]).stdout.trim();
  const checks = checksOf(url);
  return githubVerdictFromChecks(sha, checks, jobIsInfraFailure, privacyFailedOnlyForMissingSecret, localNameHits(url));
}

// Parse the summary block that scripts/ci-local.sh --update-pr writes.
function parseCiLocalBlock(body: string): { sha: string; failed: string[]; jobs: number } | undefined {
  const start = body.indexOf("<!-- ci-local:start -->");
  const end = body.indexOf("<!-- ci-local:end -->");
  if (start < 0 || end < 0 || end <= start) return undefined;
  const block = body.slice(start, end);
  const sha = block.match(/Commit: `([0-9a-f]+)`/)?.[1] ?? "";
  const failed: string[] = [];
  let jobs = 0;
  for (const m of block.matchAll(/^\| ([a-z0-9-]+) \| (\w+) \|/gm)) {
    jobs++;
    if (m[2].toLowerCase() !== "pass") failed.push(m[1]);
  }
  return { sha, failed, jobs };
}

const ENV_FAIL = /command not found|no such command:|is not installed|image .+ is missing|host ESP tools missing/i;

function isEnvFailure(log: string): boolean {
  return ENV_FAIL.test(log);
}

function localVerdictFromResult(sha: string, result: { ok: boolean; status: number; log: string }): VerdictResult {
  if (result.status === 3 || /only .* GiB free/.test(result.log)) {
    return { v: "pending", why: "not enough free disk for ci-local", sha };
  }
  if (!result.ok && isEnvFailure(result.log)) {
    const miss = result.log.match(/no such command: [`']?([\w-]+)|command not found[^\n]*|image [^\n]+ is missing|host ESP tools missing/i)?.[0] ?? "missing tool";
    return { v: "env-failure", why: `ci-local environment: ${miss.slice(0, 160)}`, sha };
  }
  if (result.ok) return { v: "merge", why: "ci-local all 8 jobs are green", sha };
  const failed = [...result.log.matchAll(/\| ([a-z0-9-]+) \| FAIL \|/g)].map((m) => m[1]);
  return { v: "failure", why: failed.length ? `ci-local failed: ${failed.join(", ")}` : "ci-local failed", sha };
}

function localVerdictFromBody(sha: string, body: string): VerdictResult {
  const block = parseCiLocalBlock(body);
  if (!block) return { v: "none", why: "no ci-local block on the PR", sha };
  if (block.sha && sha && !sha.startsWith(block.sha) && !block.sha.startsWith(sha)) {
    return { v: "pending", why: `ci-local block is for ${block.sha}, head is ${sha}`, sha };
  }
  if (block.failed.length) return { v: "failure", why: `ci-local failed: ${block.failed.join(", ")}`, sha };
  if (!block.jobs) return { v: "pending", why: "ci-local block has no job rows", sha };
  return { v: "merge", why: "ci-local all jobs in the PR body are green", sha };
}

function localVerdictOfPr(url: string): VerdictResult {
  const sha = run("gh", ["pr", "view", url, "--json", "headRefOid", "--jq", ".headRefOid"]).stdout.trim();
  const body = run("gh", ["pr", "view", url, "--json", "body", "--jq", ".body"]).stdout;
  return localVerdictFromBody(sha, body);
}

// Dry-run and live: github reads check-runs; local uses a just-run ci-local result or the PR body (no new run).
function verdict(url: string, local?: CiLocalResult): VerdictResult {
  if (GATE === "github") return githubVerdict(url);
  if (local) return localVerdictFromResult(local.sha || "", local);
  return localVerdictOfPr(url);
}

function verdictAction(v: VerdictResult): string {
  if (GATE === "local") {
    if (v.v === "merge") return "merge -> squash merge, night-log, remove awaiting-ci";
    if (v.v === "failure") return "failure -> fixer with ci-local output";
    if (v.v === "env-failure") return "env-failure -> awaiting-ci, no fixer";
    if (v.v === "pending") return "pending -> wait (disk or stale ci-local block)";
    return `${v.v} -> ${AWAITING}`;
  }
  if (v.v === "infra-failure") return `infra-failure -> ${AWAITING}, no fixer, no CI re-run`;
  if (v.v === "failure") return "failure -> fixer";
  if (v.v.startsWith("merge")) return `${v.v} -> merge${ciBlocked ? " refused (CI blocked)" : ""}`;
  return `${v.v} -> ${AWAITING}`;
}

// VERDICT_PR=<url> npx tsx .sandcastle/main.mts : print the merge verdict of one PR, change nothing.
if (process.env.VERDICT_PR && !process.env.VERDICT_TEST) {
  const v = verdict(process.env.VERDICT_PR);
  console.log(JSON.stringify({ ...v, action: verdictAction(v), gate: GATE }));
  const expect = process.env.VERDICT_EXPECT;
  process.exit(expect && expect !== v.v ? 1 : 0);
}

async function waitVerdict(url: string) {
  let last = verdict(url);
  for (let i = 0; i < 120 && (last.v === "pending" || last.v === "none"); i++) {
    await sleep(15_000);
    last = verdict(url);
  }
  return last;
}

function label(url: string, add: string[], remove: string[] = []) {
  const args = ["pr", "edit", url, ...add.flatMap((l) => ["--add-label", l]), ...remove.flatMap((l) => ["--remove-label", l])];
  const r = run("gh", args);
  if (r.status !== 0) console.log(`Cannot change the labels of ${url}: ${r.stderr.trim().slice(0, 200)}`);
}

function ensureLabels() {
  for (const [name, color, text] of [
    [AWAITING, "fbca04", "Done and reviewed, waiting for all CI checks to pass"],
    [PRIVACY_HIT, "b60205", "The local names check found a private name. A human must check."],
    [NO_PRIVACY_CI, "d4c5f9", "Merged under rule a2 while the privacy secret is missing"],
  ]) {
    const r = run("gh", ["label", "create", name, "--color", color, "--description", text]);
    if (r.status !== 0 && !/already exists/i.test(r.stderr)) console.log(`Cannot create the label ${name}: ${r.stderr.trim().slice(0, 200)}`);
  }
}

function warsawHm(): string {
  const parts = new Intl.DateTimeFormat("en-GB", {
    timeZone: "Europe/Warsaw", hour: "2-digit", minute: "2-digit", hourCycle: "h23",
  }).formatToParts(new Date());
  const h = parts.find((p) => p.type === "hour")?.value ?? "00";
  const m = parts.find((p) => p.type === "minute")?.value ?? "00";
  return `${h}:${m}`;
}

function appendNightLog(prNumber: number, mergeSha: string, headSha: string): void {
  const line = `${warsawHm()} Rust E-ink Firmware: merged #${prNumber} (sha ${mergeSha}), ci-local green on ${headSha}\n`;
  try {
    appendFileSync(NIGHT_LOG, line);
  } catch (e) {
    console.log(`Cannot write the night-log (${NIGHT_LOG}): ${`${e}`.slice(0, 200)}`);
  }
}

function prNumberOf(url: string): number {
  return Number(url.match(/\/pull\/(\d+)/)?.[1] ?? 0);
}

// Merge a PR with a merge verdict. Returns true when the PR is merged.
function mergePr(url: string, v: VerdictResult, issueNumber: number, merged: Set<number>): boolean {
  if (GATE === "github" && ciBlocked) { console.log(`Do not merge ${url}: GitHub Actions is blocked (infrastructure failure seen in this run, R12).`); return false; }
  const r = run("gh", ["pr", "merge", url, "--squash", "--match-head-commit", v.sha]);
  if (r.status !== 0) {
    // The merge can fail locally (branch delete) after GitHub merged the PR. Read the state again.
    const state = run("gh", ["pr", "view", url, "--json", "state", "--jq", ".state"]).stdout.trim();
    if (state !== "MERGED") { console.log(`The merge failed for ${url}: ${r.stderr.trim().slice(0, 200)}`); return false; }
  }
  if (v.v === "merge-without-privacy") {
    label(url, [NO_PRIVACY_CI], [AWAITING]);
    run("gh", ["pr", "comment", url, "--body", `Merged under rule a2: ${v.why}. Head commit: ${v.sha}.`]);
  } else {
    label(url, [], [AWAITING]);
  }
  const view = run("gh", ["pr", "view", url, "--json", "mergeCommit,number,state"]);
  let mergeSha = v.sha;
  let prNumber = prNumberOf(url);
  try {
    const j = JSON.parse(view.stdout || "{}") as { mergeCommit?: { oid?: string }; number?: number };
    if (j.mergeCommit?.oid) mergeSha = j.mergeCommit.oid;
    if (j.number) prNumber = j.number;
  } catch { /* use the head sha */ }
  if (GATE === "local") appendNightLog(prNumber, mergeSha, v.sha);
  if (issueNumber) {
    const state = run("gh", ["issue", "view", String(issueNumber), "--json", "state", "--jq", ".state"]).stdout.trim();
    if (state === "OPEN") run("gh", ["issue", "close", String(issueNumber), "--comment", `Merged in ${url}.`]);
    merged.add(issueNumber);
    mergedAt.set(issueNumber, Date.now());
  }
  console.log(`Merged ${url} (${v.v}: ${v.why}).${issueNumber ? ` Issue #${issueNumber} is closed.` : ""}`);
  return true;
}

function headSha(url: string): string {
  return run("gh", ["pr", "view", url, "--json", "headRefOid", "--jq", ".headRefOid"]).stdout.trim();
}

const INFRA_MARK = "CI did not run (GitHub Actions billing block).";

// Infrastructure CI failure: label awaiting-ci and add ONE comment. No fixer, no CI re-run, no retry.
function markInfraFailure(url: string, why: string, localChecks: string) {
  console.log(`CI did not run for ${url} (${why}). Label ${AWAITING}. No fixer, no CI re-run. Go to the next issue.`);
  label(url, [AWAITING]);
  const bodies = run("gh", ["pr", "view", url, "--json", "comments", "--jq", "[.comments[].body]"]);
  const done = bodies.status === 0 && (JSON.parse(bodies.stdout || "[]") as string[]).some((b) => b.startsWith(INFRA_MARK));
  if (!done) run("gh", ["pr", "comment", url, "--body", `${INFRA_MARK} Local checks: ${localChecks}`]);
}

function restoreMain(): void {
  run("git", ["checkout", "main"]);
}

function ensureEmbuild(): void {
  const dest = join(process.cwd(), "fw/e1003-fw/.embuild");
  if (!existsSync(dest) && existsSync(EMBUILD_SRC)) {
    try { symlinkSync(EMBUILD_SRC, dest); } catch (e) { console.log(`Cannot link .embuild: ${`${e}`.slice(0, 200)}`); }
  }
}

// Rebase a PR branch on origin/main and push with --force-with-lease to that branch only. Never to main.
const isProtectedBranch = (branch: string) => !branch || branch === "main" || branch === "master";

function rebaseBranchOnMain(branch: string): { ok: boolean; sha: string; why: string } {
  if (isProtectedBranch(branch)) {
    return { ok: false, sha: "", why: "refused: never rebase or force-push main" };
  }
  sh("git", ["fetch", "origin", "main", branch]);
  const co = run("git", ["checkout", "-B", branch, `origin/${branch}`]);
  if (co.status !== 0) {
    restoreMain();
    return { ok: false, sha: "", why: `cannot check out ${branch}: ${co.stderr.trim().slice(0, 200)}` };
  }
  const rb = run("git", ["rebase", "origin/main"]);
  if (rb.status !== 0) {
    run("git", ["rebase", "--abort"]);
    restoreMain();
    return { ok: false, sha: "", why: `rebase onto origin/main failed: ${(rb.stderr || rb.stdout).trim().slice(0, 300)}` };
  }
  const sha = sh("git", ["rev-parse", "HEAD"]);
  const p = run("git", ["push", "--force-with-lease", "origin", branch]);
  if (p.status !== 0) {
    restoreMain();
    return { ok: false, sha, why: `force-with-lease to ${branch} failed: ${p.stderr.trim().slice(0, 200)}` };
  }
  return { ok: true, sha, why: "rebased on origin/main" };
}

function runCiLocal(prNumber: number): CiLocalResult {
  ensureEmbuild();
  const sha = run("git", ["rev-parse", "HEAD"]).stdout.trim();
  const env: NodeJS.ProcessEnv = { ...process.env };
  if (!env.CARGO_TARGET_DIR) env.CARGO_TARGET_DIR = CARGO_TARGET_DIR_DEFAULT;
  if (!env.E1003_PRIVACY_NAMES_FILE) env.E1003_PRIVACY_NAMES_FILE = NAMES_FILE;
  const cargoBin = "/home/box/.cargo/bin";
  if (existsSync(cargoBin) && !(env.PATH ?? "").split(":").includes(cargoBin)) env.PATH = `${cargoBin}:${env.PATH ?? ""}`;
  console.log(`Run ${CI_LOCAL_SCRIPT} --update-pr ${prNumber} all on ${sha}.`);
  loopStatus = { phase: "ci-local", startedAt: new Date().toISOString(), lastOutputAt: null, note: `PR ${prNumber} ${sha.slice(0, 7)}` };
  saveStatus();
  const r = spawnSync(CI_LOCAL_SCRIPT, ["--update-pr", String(prNumber), "all"], {
    encoding: "utf8", env, maxBuffer: 64 * 1024 * 1024, stdio: ["ignore", "pipe", "pipe"], timeout: 90 * 60_000,
  });
  const log = `${r.stdout ?? ""}\n${r.stderr ?? ""}${r.error ? `\n${r.error.message}` : ""}`;
  const status = r.status ?? 1;
  if (r.error) console.log(`ci-local error: ${r.error.message}`);
  return { ok: status === 0, status, sha, log };
}

// Local merge gate for one PR: rebase, ci-local, merge or fixer. One PR at a time.
async function gateLocal(url: string, branch: string, issueNumber: number, merged: Set<number>, args: Record<string, string>): Promise<void> {
  const prn = prNumberOf(url);
  for (let attempt = 0; attempt <= MAX_FIX_ATTEMPTS; attempt++) {
    if (diskIsLow()) { logDiskWait(); label(url, [AWAITING]); restoreMain(); return; }
    const rb = rebaseBranchOnMain(branch);
    if (!rb.ok) {
      console.log(`Cannot rebase ${url}: ${rb.why}. Label ${AWAITING}.`);
      label(url, [AWAITING]);
      restoreMain();
      await ciFailed(url, issueNumber, "rebase");
      return;
    }
    const ci = runCiLocal(prn);
    restoreMain();
    const v = localVerdictFromResult(ci.sha, ci);
    if (v.v === "merge") {
      if (mergePr(url, v, issueNumber, merged)) { run("git", ["branch", "-D", branch]); return; }
      label(url, [AWAITING]);
      return;
    }
    if (v.v === "pending") {
      console.log(`Do not merge ${url} yet (${v.why}). Label ${AWAITING}.`);
      label(url, [AWAITING]);
      return;
    }
    if (v.v === "env-failure") {
      console.log(`ci-local environment failed for ${url} (${v.why}). No fixer. Label ${AWAITING}.`);
      label(url, [AWAITING]);
      await ciFailed(url, issueNumber, "env");
      return;
    }
    if (attempt === MAX_FIX_ATTEMPTS) {
      console.log(`ci-local stays red for ${url} (${v.why}). Label ${AWAITING}.`);
      label(url, [AWAITING]);
      await ciFailed(url, issueNumber, "red");
      return;
    }
    const shaBeforeFix = ci.sha;
    console.log(`ci-local failed for ${url} (${v.why}). Run the fixer (attempt ${attempt + 1}).`);
    sh("git", ["fetch", "origin", branch]);
    sh("git", ["branch", "-f", branch, `origin/${branch}`]);
    const fixBox = await sandcastle.createSandbox({ branch, sandbox: podman({ imageName: IMAGE, mounts: MOUNTS }), hooks });
    try {
      await runPhase(fixBox, {
        name: `ci-fixer-${attempt + 1}`, maxIterations: 1,
        promptFile: PROMPTS.fix,
        promptArgs: { ...args, CHECK_LOG: ci.log.slice(-12000) },
      });
    } finally {
      await fixBox.close();
    }
    sh("git", ["push", "-f", "origin", branch]);
    const shaAfter = run("git", ["rev-parse", `origin/${branch}`]).stdout.trim() || sh("git", ["rev-parse", branch]);
    if (shaAfter === shaBeforeFix) {
      console.log(`Fixer made no new commit on ${branch} (still ${shaBeforeFix.slice(0, 7)}). Stop. Label ${AWAITING}.`);
      label(url, [AWAITING]);
      await ciFailed(url, issueNumber, "no-fix-commit");
      return;
    }
  }
}

// Merge each open awaiting-ci PR that now passes the gate. One PR at a time.
// Update the branch only just before the gate (local rebase, or GitHub update-branch when green).
function sweepAwaiting(merged: Set<number>): Promise<void> {
  return sweepAwaitingAsync(merged);
}

async function sweepAwaitingAsync(merged: Set<number>): Promise<void> {
  const prs = openPrs().filter((x) => hasLabel(x, AWAITING) && !hasLabel(x, PRIVACY_HIT));
  if (GATE === "local") {
    for (const p of prs) {
      if (diskIsLow()) { logDiskWait(); return; }
      const issueNumber = issuesOfPr(p)[0] || issueOfBranch(p.headRefName);
      const args = { PROJECT, ISSUE: String(issueNumber), BRANCH: p.headRefName };
      await gateLocal(p.url, p.headRefName, issueNumber, merged, args);
    }
    return;
  }
  // github gate: read all verdicts first, so that an infrastructure failure on any PR stops all merges (R12).
  const verdicts = prs.map((p) => ({ p, v: verdict(p.url) }));
  for (const { p, v } of verdicts) {
    if ((v.v === "merge" || v.v === "merge-without-privacy") && !ciBlocked) {
      const before = headSha(p.url);
      run("gh", ["pr", "update-branch", p.url]);
      if (headSha(p.url) !== before) { console.log(`Updated ${p.url} with main. Wait for CI.`); continue; }
      mergePr(p.url, v, issueOfBranch(p.headRefName), merged);
      continue;
    }
    if (v.v === "privacy-hit") {
      label(p.url, [PRIVACY_HIT]);
      run("gh", ["pr", "comment", p.url, "--body", `Do not merge: ${v.why}. A human must check the diff.`]);
    }
    console.log(`Still ${AWAITING}: ${p.url} (${v.v}: ${v.why}).`);
  }
}

// ---------- One issue ----------

// Early xtensa check on the host (the image has no ESP toolchain). Runs after the implementer,
// before the reviewer, so a firmware compile error does not wait for the ci-local build-xtensa job.
function xtensaCheck(worktree: string): { ok: boolean; skipped: boolean; log: string } {
  const esp = `${process.env.HOME ?? "/home/box"}/export-esp.sh`;
  if (!XTENSA_EARLY || !existsSync(esp) || !existsSync(join(worktree, "fw/e1003-fw/Cargo.toml"))) {
    return { ok: true, skipped: true, log: "early xtensa check skipped (disabled or no host ESP toolchain)" };
  }
  const embuild = join(worktree, "fw/e1003-fw/.embuild");
  if (!existsSync(embuild) && existsSync(EMBUILD_SRC)) { try { symlinkSync(EMBUILD_SRC, embuild); } catch { /* cargo builds it */ } }
  const env: NodeJS.ProcessEnv = { ...RUN_ENV, CARGO_TARGET_DIR: process.env.CARGO_TARGET_DIR ?? CARGO_TARGET_DIR_DEFAULT, CARGO_TERM_COLOR: "never" };
  env.PATH = `/home/box/.rustup/toolchains/esp/bin:/home/box/.cargo/bin:${env.PATH ?? ""}`;
  const started = Date.now();
  const r = spawnSync("bash", ["-c", `. '${esp}' && cd fw/e1003-fw && cargo check --release --locked 2>&1 | tail -n 120; exit \${PIPESTATUS[0]}`], {
    cwd: worktree, encoding: "utf8", env, maxBuffer: 16 * 1024 * 1024, stdio: ["ignore", "pipe", "pipe"], timeout: 45 * 60_000,
  });
  const log = `${r.stdout ?? ""}${r.stderr ?? ""}${r.error ? `\n${r.error.message}` : ""}`;
  console.log(`Early xtensa cargo check: exit ${r.status ?? "none"} in ${Math.round((Date.now() - started) / 1000)} s.`);
  return { ok: r.status === 0, skipped: false, log };
}

async function workOn(issue: Issue, iteration: number, merged: Set<number>) {
  console.log(`\n=== Iteration ${iteration}/${MAX_ITERATIONS}: issue #${issue.number} ${issue.title} ===\n`);
  currentIssue = issue.number;

  // Resume an open PR for this issue (for example after the loop stopped in an earlier run).
  const existing = openPrs().find((p) => p.headRefName.startsWith(`sandcastle/issue-${issue.number}-`));
  const branch: string = existing?.headRefName ?? `sandcastle/issue-${issue.number}-${Date.now()}`;
  const args = { PROJECT, ISSUE: String(issue.number), BRANCH: branch };
  let passed = Boolean(existing);
  // The local check result for the PR comment (github infra-failure path).
  let localChecks = existing ? `pass in an earlier loop run (${CHECK_NAMES})` : "not run";
  if (existing) {
    console.log(`Resume the open PR ${existing.url}.`);
    sh("git", ["fetch", "origin", branch]);
    sh("git", ["branch", "-f", branch, `origin/${branch}`]);
  } else {
    const sandbox = await sandcastle.createSandbox({ branch, sandbox: podman({ imageName: IMAGE, mounts: MOUNTS }), hooks });
    try {
      const implement = await runPhase(sandbox, {
        name: "implementer", maxIterations: 1,
        promptFile: PROMPTS.implement, promptArgs: args,
      });
      if (!implement.commits.length) { console.log(`No commits for #${issue.number}. Skip this issue in this run.`); SKIP.add(issue.number); return; }

      for (let attempt = 0; ; attempt++) {
        loopStatus = { ...loopStatus, phase: "xtensa-check", startedAt: new Date().toISOString(), lastOutputAt: null, note: `attempt ${attempt}` };
        saveStatus();
        const x = xtensaCheck(sandbox.worktreePath);
        if (x.ok || attempt >= XTENSA_FIX_ATTEMPTS) {
          if (!x.ok) console.log(`Early xtensa check still fails after ${XTENSA_FIX_ATTEMPTS} fixes. Continue; ci-local build-xtensa decides.`);
          break;
        }
        const xlog = `## early xtensa check (host): cd fw/e1003-fw && cargo check --release --locked\nThe sandbox has no xtensa toolchain. Fix the compile errors below by reading the code.\n${x.log.slice(-12000)}`;
        await runPhase(sandbox, {
          name: `xtensa-fixer-${attempt + 1}`, maxIterations: 1,
          promptFile: PROMPTS.fix, promptArgs: { ...args, CHECK_LOG: xlog }, checkLog: xlog,
        });
      }

      await runPhase(sandbox, {
        name: "reviewer", maxIterations: 1,
        promptFile: PROMPTS.review, promptArgs: args,
      });

      for (let attempt = 0; attempt <= MAX_FIX_ATTEMPTS; attempt++) {
        const result = await runChecks(sandbox);
        localChecks = result.ok ? `pass (${CHECK_NAMES}), attempt ${attempt}` : `fail (attempt ${attempt})`;
        if (result.ok) { passed = true; break; }
        console.log(`Checks failed for #${issue.number} (attempt ${attempt}).`);
        if (attempt === MAX_FIX_ATTEMPTS) break;
        await runPhase(sandbox, {
          name: `fixer-${attempt + 1}`, maxIterations: 1,
          promptFile: PROMPTS.fix,
          promptArgs: { ...args, CHECK_LOG: result.log.slice(-12000) }, checkLog: result.log.slice(-12000),
        });
      }
    } finally {
      await sandbox.close();
    }
  }

  if (!passed) {
    console.log(`Issue #${issue.number} cannot pass the checks. Skip this issue in this run.`);
    sh("git", ["push", "-f", "origin", branch]);
    sh("gh", ["issue", "comment", String(issue.number), "--body",
      `Sandcastle skipped this issue. The local checks failed after ${MAX_FIX_ATTEMPTS} fix attempts. Branch: \`${branch}\`.`]);
    SKIP.add(issue.number);
    return;
  }

  // Force-push only to the issue branch, never to main.
  if (!existing) sh("git", ["push", "-f", "origin", branch]);
  const log = sh("git", ["log", "--reverse", "--format=%B", `main..${branch}`]);
  // Tomasz 2026-11-10: every named feature must be verifiable. The implementer
  // should put ## Verification in the commit message. If it is missing, add the section.
  const verification = log.includes("## Verification")
    ? ""
    : "\n\n## Verification\n\n**Missing: no commit has a Verification section with a command and its real output. A reviewer must add it before the merge.**\n\n- (a) Automated test: the command and the pasted tail of its real output.\n- (b) Show on the device: for UI, an e1003-sim tap or fixture, or the test-pattern build (#72) in a device-queue slot.\n- (c) Photo: via the device queue (the coordinator takes the photo for later review).\n- Performance issue: a before/after table with the measured numbers.";
  const url: string = existing ? existing.url : sh("gh", ["pr", "create", "--base", "main", "--head", branch,
    "--title", issue.title,
    "--body", `This PR implements #${issue.number}.\n\n${log}\n\nThe local checks pass: ${CHECK_NAMES}.${verification}\n\nCloses #${issue.number}`]);
  console.log(`PR: ${url}`);
  if (!existing) await emit("pr_opened", { issue: issue.number, pr: prNumberOf(url) });

  if (GATE === "local") {
    await gateLocal(url, branch, issue.number, merged, args);
    return;
  }

  let hasChecks = false;
  for (let wait = 0; wait < 12 && !hasChecks; wait++) {
    await sleep(15_000);
    hasChecks = (checksOf(url) ?? []).length > 0;
  }
  if (!hasChecks) {
    console.log(`No CI checks started for ${url}. Do not merge. Label ${AWAITING} and go to the next issue.`);
    label(url, [AWAITING]);
    return;
  }
  for (let attempt = 0; attempt <= MAX_FIX_ATTEMPTS; attempt++) {
    let v = await waitVerdict(url);
    if (v.v === "infra-failure") { markInfraFailure(url, v.why, localChecks); return; }
    if ((v.v === "merge" || v.v === "merge-without-privacy") && !ciBlocked) {
      // Update the branch with main only just before a merge. A new head needs a new CI result.
      const before = headSha(url);
      run("gh", ["pr", "update-branch", url]);
      if (headSha(url) !== before) {
        await sleep(20_000);
        v = await waitVerdict(url);
        if (v.v === "infra-failure") { markInfraFailure(url, v.why, localChecks); return; }
      }
    }
    if (v.v === "merge" || v.v === "merge-without-privacy") {
      if (mergePr(url, v, issue.number, merged)) { run("git", ["branch", "-D", branch]); return; }
      label(url, [AWAITING]);
      return;
    }
    if (v.v === "privacy-hit") {
      console.log(`Do not merge ${url}: ${v.why}. Label ${PRIVACY_HIT}.`);
      label(url, [PRIVACY_HIT, AWAITING]);
      run("gh", ["pr", "comment", url, "--body", `Do not merge: ${v.why}. A human must check the diff.`]);
      return;
    }
    if (v.v !== "failure" || attempt === MAX_FIX_ATTEMPTS) {
      console.log(`Do not merge ${url} (${v.v}: ${v.why}). Label ${AWAITING} and go to the next issue.`);
      label(url, [AWAITING]);
      return;
    }
    // CI failed. Give the CI log to the fixer agent, push the fix, and wait for CI again.
    console.log(`CI failed for ${url} (${v.why}). Run the fixer (attempt ${attempt + 1}).`);
    sh("git", ["fetch", "origin", branch]);
    sh("git", ["branch", "-f", branch, `origin/${branch}`]);
    const fixBox = await sandcastle.createSandbox({ branch, sandbox: podman({ imageName: IMAGE, mounts: MOUNTS }), hooks });
    try {
      await runPhase(fixBox, {
        name: `ci-fixer-${attempt + 1}`, maxIterations: 1,
        promptFile: PROMPTS.fix,
        promptArgs: { ...args, CHECK_LOG: failedCiLog(url).slice(-12000) },
      });
    } finally {
      await fixBox.close();
    }
    sh("git", ["push", "-f", "origin", branch]);
  }
}

// ---------- Verdict unit tests (VERDICT_TEST=1, no network) ----------

function runVerdictTests(): number {
  let fails = 0;
  const check = (name: string, ok: boolean, detail = "") => {
    if (ok) console.log(`ok   ${name}`);
    else { console.log(`FAIL ${name}${detail ? `: ${detail}` : ""}`); fails++; }
  };
  const eq = (name: string, got: string, want: string) => check(name, got === want, `got ${got}, want ${want}`);

  const green: Check[] = ["format", "lint", "test", "deny", "build-xtensa", "actionlint", "privacy", "secrets"]
    .map((name) => ({ name, bucket: "pass", link: "" }));
  eq("github: all green -> merge", githubVerdictFromChecks("abc", green).v, "merge");

  const pending = green.map((c) => c.name === "test" ? { ...c, bucket: "pending" } : c);
  eq("github: pending -> pending", githubVerdictFromChecks("abc", pending).v, "pending");

  const failed = green.map((c) => c.name === "test" ? { ...c, bucket: "fail", link: "https://x/job/1" } : c);
  eq("github: test fail -> failure", githubVerdictFromChecks("abc", failed).v, "failure");

  const allInfra = green.map((c) => ({ ...c, bucket: "fail", link: "https://x/job/9" }));
  const beforeBlocked = ciBlocked;
  const infra = githubVerdictFromChecks("abc", allInfra, () => ({ infra: true, why: "0 steps, no runner, billing" }));
  eq("github: all jobs infra -> infra-failure", infra.v, "infra-failure");
  check("github: infra-failure sets ciBlocked", ciBlocked === true);
  ciBlocked = beforeBlocked;

  eq("github: no checks -> none", githubVerdictFromChecks("abc", []).v, "none");
  eq("github: cannot read -> pending", githubVerdictFromChecks("", undefined).v, "pending");

  const noPriv = green.filter((c) => c.name !== "privacy");
  eq("github: no privacy job -> privacy-blocked", githubVerdictFromChecks("abc", noPriv).v, "privacy-blocked");

  const privFail = green.map((c) => c.name === "privacy" ? { ...c, bucket: "fail", link: "https://x/job/2" } : c);
  eq(
    "github: privacy missing-secret + 0 name hits -> merge-without-privacy",
    githubVerdictFromChecks("abc", privFail, undefined, () => ({ ok: true, why: "missing secret" }), { hits: 0, files: [] }).v,
    "merge-without-privacy",
  );
  eq(
    "github: privacy missing-secret + name hits -> privacy-hit",
    githubVerdictFromChecks("abc", privFail, undefined, () => ({ ok: true, why: "missing secret" }), { hits: 2, files: ["x.rs"] }).v,
    "privacy-hit",
  );

  const blockGreen = `intro\n<!-- ci-local:start -->\n### ci-local\n\nCommit: \`abcdef1\`\n\n| Job | Result | Time |\n|---|---|---|\n| format | pass | 0 s |\n| lint | pass | 1 s |\n| test | pass | 18 s |\n| deny | pass | 27 s |\n| build-xtensa | pass | 1 s |\n| actionlint | pass | 0 s |\n| privacy | pass | 10 s |\n| secrets | pass | 1 s |\n<!-- ci-local:end -->\n`;
  eq("local: body all green, matching sha -> merge", localVerdictFromBody("abcdef1deadbeef", blockGreen).v, "merge");
  eq("local: body sha mismatch -> pending", localVerdictFromBody("9999999", blockGreen).v, "pending");
  const blockRed = blockGreen.replace("| test | pass | 18 s |", "| test | FAIL | 18 s |");
  eq("local: body test FAIL -> failure", localVerdictFromBody("abcdef1deadbeef", blockRed).v, "failure");
  eq("local: no block -> none", localVerdictFromBody("abc", "no block here").v, "none");

  eq("local: ci-local exit 0 -> merge", localVerdictFromResult("sha1", { ok: true, status: 0, log: "all pass" }).v, "merge");
  eq(
    "local: ci-local test FAIL -> failure",
    localVerdictFromResult("sha1", { ok: false, status: 1, log: "| test | FAIL | 9 s |\n" }).v,
    "failure",
  );
  eq(
    "local: ci-local disk (exit 3) -> pending",
    localVerdictFromResult("sha1", { ok: false, status: 3, log: "ci-local: only 4 GiB free on /." }).v,
    "pending",
  );
  eq(
    "local: missing llvm-cov -> env-failure",
    localVerdictFromResult("sha1", { ok: false, status: 1, log: "error: no such command: llvm-cov" }).v,
    "env-failure",
  );
  eq(
    "local: cargo-deny command not found -> env-failure",
    localVerdictFromResult("sha1", { ok: false, status: 1, log: "cargo-deny: command not found" }).v,
    "env-failure",
  );
  check("env-failure is not a fixer case", verdictAction(localVerdictFromResult("sha1", { ok: false, status: 1, log: "error: no such command: llvm-cov" })).includes("no fixer"));
  const issue35 = "Blocked by #10\nBlocked by #14\nBlocked by #15\nBlocked by #16\nBlocked by #17\nBlocked by #18\n";
  const b35 = blockersOf(issue35);
  check("blockersOf reads one number per Blocked-by line", JSON.stringify(b35) === JSON.stringify([10, 14, 15, 16, 17, 18]), `got ${b35}`);
  check("blockersOf: #17 still in the list while that issue is open", b35.includes(17));
  check("blockersOf: a closed number is still parsed (open-set is applied later)", b35.includes(16));
  check("blockersOf: comma list", JSON.stringify(blockersOf("Blocked by #10, #14 and #15\n")) === JSON.stringify([10, 14, 15]));
  check("blockersOf: none", blockersOf("No blockers here. See #17 in the text.").length === 0);
  check("local: disk why mentions disk", localVerdictFromResult("sha1", { ok: false, status: 3, log: "ci-local: only 4 GiB free on /." }).why.includes("disk"));

  check("force-with-lease guard rejects main", isProtectedBranch("main"));
  check("force-with-lease guard rejects an empty branch", isProtectedBranch(""));
  check("force-with-lease guard allows a PR branch", !isProtectedBranch("sandcastle/issue-17-1"));
  check("disk guard: 7.9 GiB is low", diskIsLowAt(7.9, 8));
  check("disk guard: 8.0 GiB is enough", !diskIsLowAt(8.0, 8));
  const mergeMs = Date.parse("2026-11-10T12:00:00Z");
  check("#97: reopened after the merge -> take it again",
    reopenedAfterMerge([{ event: "closed", created_at: "2026-11-10T12:00:01Z" }, { event: "reopened", created_at: "2026-11-10T13:00:00Z" }], mergeMs));
  check("#97: reopened before the merge -> stay merged",
    !reopenedAfterMerge([{ event: "reopened", created_at: "2026-11-10T11:00:00Z" }, { event: "closed", created_at: "2026-11-10T12:00:01Z" }], mergeMs));
  check("#97: no reopen event -> stay merged", !reopenedAfterMerge([{ event: "closed", created_at: "2026-11-10T12:00:01Z" }], mergeMs));
  const block = parseCiLocalBlock(blockGreen);
  check("ci-local block: 8 job rows", block?.jobs === 8, `got ${block?.jobs}`);

  // Prompt size guard (#143: reviewer prompt was 162931 bytes, Cursor argv max 122880).
  const big = `# TASK\nreview\n<!-- inline-start: .sandcastle/context/review-diff.patch -->\n${"d".repeat(162000)}\n<!-- inline-end -->\n# RULES\nkeep this tail\n`;
  const fit = fitPrompt(big, 100000);
  check("prompt guard: 162 kB prompt fits in 100000 bytes", fit.after <= 100000, `got ${fit.after}`);
  check("prompt guard: trims the inline block and names the file", fit.prompt.includes("full content is in .sandcastle/context/review-diff.patch"));
  check("prompt guard: keeps the text outside the inline block", fit.prompt.startsWith("# TASK") && fit.prompt.includes("keep this tail"));
  check("prompt guard: small prompt is not changed", fitPrompt("short prompt", 100000).prompt === "short prompt");
  const noBlock = fitPrompt(`head ${"x".repeat(150000)} tail-end`, 100000);
  check("prompt guard: no inline block -> middle trim under the limit", noBlock.after <= 100000 && noBlock.prompt.endsWith("tail-end"), `got ${noBlock.after}`);
  check("prompt guard: cutBytes keeps whole UTF-8 characters", cutBytes("łłł", 3) === "ł" && bytes(cutBytes("ąę", 3)) === 2);
  let seen = "";
  const wrapped = guardPrompt({ buildPrintCommand: (o: { prompt: string }) => { seen = o.prompt; return { command: "x" }; } }, "test", () => {});
  wrapped.buildPrintCommand({ prompt: big });
  check("prompt guard: provider wrapper passes a fitted prompt", bytes(seen) <= PROMPT_MAX_BYTES, `got ${bytes(seen)}`);

  if (fails) console.log(`\n${fails} verdict test(s) failed.`);
  else console.log("\nAll verdict tests passed.");
  return fails;
}

if (process.env.VERDICT_TEST) {
  process.exit(runVerdictTests());
}

// ---------- Main loop ----------

process.on("unhandledRejection", (e) => console.log(`Unhandled rejection: ${`${e}`.slice(0, 300)}`));
const merged = new Set<number>();
setAgent(Math.max(0, AGENTS.findIndex((a) => a.label.includes(process.env.START_MODEL ?? CLAUDE_MODEL))), "start");
ensureLabels();
console.log(`Merge gate: ${GATE} (E1003_GATE). Disk guard: ${LOOP_MIN_FREE_GIB} GiB.`);

// A kill (SIGTERM or SIGINT) writes state "stopped". The loop-health routine then sees a planned stop.
for (const sig of ["SIGTERM", "SIGINT"] as const) {
  process.on(sig, () => { console.log(`Got ${sig}. Stopping.`); setState("stopped"); process.exit(sig === "SIGTERM" ? 143 : 130); });
}

let iteration = 0;
let idle = 0;
let errors = 0;
let crashed = false;
try {
  while (iteration < MAX_ITERATIONS) {
    try {
      sh("git", ["checkout", "main"]);
      sh("git", ["pull", "--rebase", "origin", "main"]);
      if (diskIsLow()) {
        logDiskWait();
        await sleep(DISK_SLEEP_MINUTES * 60_000);
        continue;
      }
      await sweepAwaiting(merged);
      let issue = nextIssue(merged);
      if (!issue) {
        // The issue list can be stale just after a merge. Wait and try again one time.
        await sleep(30_000);
        issue = nextIssue(merged);
      }
      errors = 0;
      if (!issue) {
        if (idle >= MAX_IDLE) { console.log(`No free issue after ${MAX_IDLE} idle cycles. Stopping.`); break; }
        idle++;
        console.log(`${new Date().toISOString()} No free issue. Sleep ${IDLE_MINUTES} min (idle ${idle}/${MAX_IDLE}).`);
        currentIssue = null;
        loopStatus = { phase: "idle", startedAt: new Date().toISOString(), lastOutputAt: null, note: `idle ${idle}/${MAX_IDLE}` };
        setState("idle");
        if (idleEdge.idle()) await emit("loop_idle");
        await sleep(IDLE_MINUTES * 60_000);
        continue;
      }
      idle = 0;
      idleEdge.busy();
      loopState = "running";
      if (diskIsLow()) {
        logDiskWait();
        await sleep(DISK_SLEEP_MINUTES * 60_000);
        continue;
      }
      iteration++;
      await workOn(issue, iteration, merged);
    } catch (error) {
      if (error instanceof FatalError) { console.log(`Stopping: ${error.message}`); process.exitCode = 1; crashed = true; break; }
      errors++;
      console.log(`${new Date().toISOString()} Error in the loop (${errors}/${MAX_ERRORS}): ${`${error}`.slice(0, 300)}. Wait ${ERROR_MINUTES} min and continue.`);
      if (errors >= MAX_ERRORS) { console.log("Too many errors in a row. Stopping."); process.exitCode = 1; crashed = true; break; }
      await sleep(ERROR_MINUTES * 60_000);
    }
  }
} catch (error) {
  // An error that escapes the main loop (A5.1): tell the owner bot, then stop.
  console.log(`${new Date().toISOString()} Loop crashed: ${`${error}`.slice(0, 300)}`);
  process.exitCode = 1;
  crashed = true;
}

if (crashed) {
  setState("stopped");
  await emit("loop_crashed", { issue: currentIssue });
} else {
  setState("done");
  await emit("done");
}
console.log("\nAll done.");
