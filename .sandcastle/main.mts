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
//   6. Push the branch, open a PR, wait for CI, squash-merge, close the issue.
// Merge rule a2 (coordinator for tomiwu, 2026-11-10): merge only when all CI checks are green, with one
// exception: the "privacy" job may be red ONLY when its log shows that the secret E1003_PRIVACY_NAMES is
// missing, and the local names check (host side) finds no name in the added lines of the PR diff. Such a PR
// gets the label "merged-without-privacy-ci". Never merge on red or pending, never force-push main, never skip hooks.
// A PR that is done but cannot merge stays open with the label "awaiting-ci". Its issue counts as in progress.
// Infrastructure CI failure (rule R12, 2026-11-10): when every failed CI job never started (0 steps, no runner)
// and GitHub says why (annotation "The job was not started because recent account payments have failed or your
// spending limit needs to be increased"), the code is not the cause. The loop does NOT run the fixer, does NOT
// re-run CI and does NOT retry. It labels the PR "awaiting-ci", adds one comment with the local check result,
// and goes to the next free issue. After the loop sees such a failure, it merges nothing in this run.
// The awaiting-ci sweep only reads the check state. It updates a branch (a new CI run) only just before a merge.
// Any open PR that is linked to an issue (closing reference or branch "issue-<N>-...") marks that issue as in progress.
// When no issue is free, the loop sleeps IDLE_MINUTES and checks again (and merges awaiting-ci PRs that became green).
// Every gh/git call retries on transient errors (EOF, 5xx, timeouts, network): 5 tries, backoff 10 s to 270 s.
// An error in one iteration does not stop the loop: the loop logs it, waits ERROR_MINUTES and continues.
// Agents run on the local machine only. Never use Cursor cloud agents or other cloud agents.
// Agent chain (tomiwu, 2026-11-09): Claude Code first. When Claude stalls (usage limit or error),
// change to the local Cursor CLI with Composer 2.5, then with Grok. When all agents stall,
// pause PAUSE_MINUTES and start again with Claude Code, max MAX_PAUSES times.
//
// Usage:
//   MAX_ITERATIONS=10 npx tsx .sandcastle/main.mts
//   DRY_RUN=1 npx tsx .sandcastle/main.mts      (print the next issue, run no agent)
//   SKIP_ISSUES=12,14 npx tsx .sandcastle/main.mts
//   VERDICT_PR=<url> npx tsx .sandcastle/main.mts  (print the merge verdict of one PR, change nothing)
//   VERDICT_PR=<url> VERDICT_EXPECT=infra-failure npx tsx .sandcastle/main.mts  (exit 1 if the verdict differs)

import * as sandcastle from "@ai-hero/sandcastle";
import { podman } from "@ai-hero/sandcastle/sandboxes/podman";
import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const MAX_ITERATIONS = Number(process.env.MAX_ITERATIONS ?? "10");
const MAX_FIX_ATTEMPTS = Number(process.env.MAX_FIX_ATTEMPTS ?? "3");
const CLAUDE_MODEL = process.env.CLAUDE_MODEL ?? "claude-sonnet-5-5";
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

// Project-specific settings. Edit .sandcastle/checks.json, not this file.
interface Config { setup: string; checks: [string, string][] }
const CONFIG: Config = JSON.parse(readFileSync(".sandcastle/checks.json", "utf8"));
const CHECK_NAMES = CONFIG.checks.map(([, cmd]) => `\`${cmd}\``).join(", ");

// An error that must stop the loop (all agents stalled too many times).
class FatalError extends Error {}

type RunOptions = Omit<Parameters<sandcastle.Sandbox["run"]>[0], "agent">;

const AGENTS = [
  { label: `Claude Code (${CLAUDE_MODEL})`, make: () => sandcastle.claudeCode(CLAUDE_MODEL) },
  { label: `Cursor CLI (${COMPOSER_MODEL})`, make: () => sandcastle.cursor(COMPOSER_MODEL) },
  { label: `Cursor CLI (${GROK_MODEL})`, make: () => sandcastle.cursor(GROK_MODEL) },
];
let agentIndex = 0;
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
let pauses = 0;
// Text that shows that the agent stalled: usage limit, credits, auth or model errors.
const STALL = /usage limit|rate limit|limit reached|hit your limit|quota|credit balance|out of (fast )?requests|insufficient|overloaded|api key is invalid|authentication required|not logged in|cannot use this model|named models unavailable/i;

function setAgent(index: number, reason: string) {
  agentIndex = index;
  const line = `${new Date().toISOString()} ${AGENTS[agentIndex].label} (${reason})`;
  console.log(`Agent: ${line}`);
  writeFileSync(MODEL_FILE, `${line}\n`);
}

function logHasStall(name?: string): boolean {
  try {
    const dir = ".sandcastle/logs";
    const files = readdirSync(dir).filter((f) => name && f.endsWith(`-${name}.log`))
      .map((f) => join(dir, f)).sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs);
    return files.length > 0 && STALL.test(readFileSync(files[0], "utf8").slice(-4000));
  } catch {
    return false;
  }
}

// Run one agent phase. On a stall, change to the next agent of the chain and run the phase again.
async function runPhase(sandbox: sandcastle.Sandbox, options: RunOptions) {
  for (;;) {
    let failure = "";
    try {
      const result = await sandbox.run({ idleTimeoutSeconds: 1800, ...options, agent: AGENTS[agentIndex].make() });
      if (result.commits.length || !logHasStall(options.name)) return result;
      failure = "stall text in the agent log";
    } catch (error) {
      failure = `${error}`.slice(0, 300);
    }
    console.log(`${AGENTS[agentIndex].label} stalled in ${options.name}: ${failure}`);
    if (agentIndex + 1 < AGENTS.length) { setAgent(agentIndex + 1, `fallback after: ${failure.slice(0, 120)}`); continue; }
    if (pauses >= MAX_PAUSES) throw new FatalError(`All agents stalled ${MAX_PAUSES + 1} times. Last error: ${failure}`);
    pauses++;
    console.log(`All agents stalled. Pause ${PAUSE_MINUTES} min (pause ${pauses}/${MAX_PAUSES}).`);
    await sleep(PAUSE_MINUTES * 60_000);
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

function nextIssue(merged: Set<number>): Issue | undefined {
  const open: Issue[] = JSON.parse(
    sh("gh", ["issue", "list", "--state", "open", "--label", LABEL, "--limit", "100", "--json", "number,title,body,labels"]),
  );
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
  const ready = free.filter((i) => {
    const blockers = [...i.body.matchAll(/Blocked by\s+((?:#\d+[\s,and]*)+)/gi)]
      .flatMap((m) => [...m[1].matchAll(/#(\d+)/g)].map((n) => Number(n[1])));
    return blockers.every((b) => !openNumbers.has(b));
  });
  // Highest priority first, then lowest number. The loop reads the labels again before each iteration.
  ready.sort((a, b) => priority(a) - priority(b) || a.number - b.number);
  if (free.length && !ready.length) console.log("All free issues are blocked.");
  if (inProgress.size) console.log(`In progress (open PR, ${AWAITING} or ${PRIVACY_HIT}): ${[...inProgress].map((n) => `#${n}`).join(", ")}.`);
  // The issue list can be stale just after a merge. Check the state of the issue again.
  return ready.find((i) => sh("gh", ["issue", "view", String(i.number), "--json", "state", "--jq", ".state"]) === "OPEN");
}

// Collect the last lines of the log of each failed CI job of a PR.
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

if (process.env.DRY_RUN) {
  const issue = nextIssue(new Set());
  console.log(issue ? `Next issue: #${issue.number} ${issue.title}` : "No ready issue.");
  process.exit(0);
}

// ---------- Merge rule a2 ----------

// IGNORE_CHECKS: jobs to ignore. Default: none. Every check must be green, except the privacy rule below.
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

// ---------- Infrastructure CI failure (R12) ----------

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

// After the loop sees an infrastructure failure, it merges nothing in this run (R12: no merge while Actions is blocked).
let ciBlocked = false;

type Verdict = "none" | "pending" | "failure" | "infra-failure" | "merge" | "merge-without-privacy" | "privacy-blocked" | "privacy-hit";
function verdict(url: string): { v: Verdict; why: string; sha: string } {
  const sha = run("gh", ["pr", "view", url, "--json", "headRefOid", "--jq", ".headRefOid"]).stdout.trim();
  const checks = checksOf(url);
  if (!checks || !sha) return { v: "pending", why: "cannot read the checks", sha };
  if (!checks.length) return { v: "none", why: "no checks", sha };
  const bad = (c: Check) => c.bucket === "fail" || c.bucket === "cancel";
  const allBad = checks.filter(bad);
  if (allBad.length) {
    const infra = allBad.map((c) => jobIsInfraFailure(c.link));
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
    const p = privacyFailedOnlyForMissingSecret(c.link);
    if (!p.ok) return { v: "privacy-blocked", why: p.why, sha };
  }
  const names = localNameHits(url);
  if (!names) return { v: "privacy-blocked", why: "the local names check cannot run", sha };
  if (names.hits) return { v: "privacy-hit", why: `the local names check found ${names.hits} hit(s) in: ${names.files.join(", ")}`, sha };
  return { v: "merge-without-privacy", why: "all checks except privacy are green; privacy failed only because E1003_PRIVACY_NAMES is missing; the local names check found 0 hits", sha };
}

// VERDICT_PR=<url> npx tsx .sandcastle/main.mts : print the merge verdict of one PR, change nothing.
if (process.env.VERDICT_PR) {
  const v = verdict(process.env.VERDICT_PR);
  // The action that the loop takes for this verdict (no change is made here).
  const action = v.v === "infra-failure" ? `infra-failure -> ${AWAITING}, no fixer, no CI re-run`
    : v.v === "failure" ? "failure -> fixer" : v.v.startsWith("merge") ? `${v.v} -> merge${ciBlocked ? " refused (CI blocked)" : ""}` : `${v.v} -> ${AWAITING}`;
  console.log(JSON.stringify({ ...v, action }));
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

// Merge a PR with a merge verdict. Returns true when the PR is merged.
function mergePr(url: string, v: { v: Verdict; why: string; sha: string }, issueNumber: number, merged: Set<number>): boolean {
  if (ciBlocked) { console.log(`Do not merge ${url}: GitHub Actions is blocked (infrastructure failure seen in this run, R12).`); return false; }
  const r = run("gh", ["pr", "merge", url, "--squash", "--delete-branch", "--match-head-commit", v.sha]);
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
  if (issueNumber) {
    const state = run("gh", ["issue", "view", String(issueNumber), "--json", "state", "--jq", ".state"]).stdout.trim();
    if (state === "OPEN") run("gh", ["issue", "close", String(issueNumber), "--comment", `Merged in ${url}.`]);
    merged.add(issueNumber);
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

// Merge each open awaiting-ci PR that now passes rule a2. This sweep only reads the check state.
// It updates the branch with main (a new CI run) only when the PR can merge, just before the merge.
function sweepAwaiting(merged: Set<number>) {
  const prs = openPrs().filter((x) => hasLabel(x, AWAITING) && !hasLabel(x, PRIVACY_HIT));
  // Read all verdicts first, so that an infrastructure failure on any PR stops all merges (R12).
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

async function workOn(issue: Issue, iteration: number, merged: Set<number>) {
  console.log(`\n=== Iteration ${iteration}/${MAX_ITERATIONS}: issue #${issue.number} ${issue.title} ===\n`);

  // Resume an open PR for this issue (for example after the loop stopped in an earlier run).
  const existing = openPrs().find((p) => p.headRefName.startsWith(`sandcastle/issue-${issue.number}-`));
  const branch: string = existing?.headRefName ?? `sandcastle/issue-${issue.number}-${Date.now()}`;
  const args = { PROJECT, ISSUE: String(issue.number), BRANCH: branch };
  let passed = Boolean(existing);
  // The local check result for the PR comment. The loop opens a PR only after the local checks pass.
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
        promptFile: "./.sandcastle/implement-prompt.md", promptArgs: args,
      });
      if (!implement.commits.length) { console.log(`No commits for #${issue.number}. Skip this issue in this run.`); SKIP.add(issue.number); return; }

      await runPhase(sandbox, {
        name: "reviewer", maxIterations: 1,
        promptFile: "./.sandcastle/review-prompt.md", promptArgs: args,
      });

      for (let attempt = 0; attempt <= MAX_FIX_ATTEMPTS; attempt++) {
        const result = await runChecks(sandbox);
        localChecks = result.ok ? `pass (${CHECK_NAMES}), attempt ${attempt}` : `fail (attempt ${attempt})`;
        if (result.ok) { passed = true; break; }
        console.log(`Checks failed for #${issue.number} (attempt ${attempt}).`);
        if (attempt === MAX_FIX_ATTEMPTS) break;
        await runPhase(sandbox, {
          name: `fixer-${attempt + 1}`, maxIterations: 1,
          promptFile: "./.sandcastle/fix-prompt.md",
          promptArgs: { ...args, CHECK_LOG: result.log.slice(-12000) },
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
  const url: string = existing ? existing.url : sh("gh", ["pr", "create", "--base", "main", "--head", branch,
    "--title", issue.title,
    "--body", `This PR implements #${issue.number}.\n\n${sh("git", ["log", "--reverse", "--format=%B", `main..${branch}`])}\n\nThe local checks pass: ${CHECK_NAMES}.\n\nCloses #${issue.number}`]);
  console.log(`PR: ${url}`);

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
        promptFile: "./.sandcastle/fix-prompt.md",
        promptArgs: { ...args, CHECK_LOG: failedCiLog(url).slice(-12000) },
      });
    } finally {
      await fixBox.close();
    }
    sh("git", ["push", "-f", "origin", branch]);
  }
}

// ---------- Main loop ----------

process.on("unhandledRejection", (e) => console.log(`Unhandled rejection: ${`${e}`.slice(0, 300)}`));
const merged = new Set<number>();
setAgent(Math.max(0, AGENTS.findIndex((a) => a.label.includes(process.env.START_MODEL ?? CLAUDE_MODEL))), "start");
ensureLabels();

let iteration = 0;
let idle = 0;
let errors = 0;
while (iteration < MAX_ITERATIONS) {
  try {
    sh("git", ["checkout", "main"]);
    sh("git", ["pull", "--rebase", "origin", "main"]);
    sweepAwaiting(merged);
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
      await sleep(IDLE_MINUTES * 60_000);
      continue;
    }
    idle = 0;
    iteration++;
    await workOn(issue, iteration, merged);
  } catch (error) {
    if (error instanceof FatalError) { console.log(`Stopping: ${error.message}`); process.exitCode = 1; break; }
    errors++;
    console.log(`${new Date().toISOString()} Error in the loop (${errors}/${MAX_ERRORS}): ${`${error}`.slice(0, 300)}. Wait ${ERROR_MINUTES} min and continue.`);
    if (errors >= MAX_ERRORS) { console.log("Too many errors in a row. Stopping."); process.exitCode = 1; break; }
    await sleep(ERROR_MINUTES * 60_000);
  }
}

console.log("\nAll done.");
