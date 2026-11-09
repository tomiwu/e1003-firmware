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
// The loop stops when no issue is ready, or when an issue cannot pass.
// Agents run on the local machine only. Never use Cursor cloud agents or other cloud agents.
// Agent chain (Tomasz, 2026-11-09): Claude Code first. When Claude stalls (usage limit or error),
// change to the local Cursor CLI with Composer 2.5, then with Grok. When all agents stall,
// pause PAUSE_MINUTES and start again with Claude Code, max MAX_PAUSES times.
//
// Usage:
//   MAX_ITERATIONS=10 npx tsx .sandcastle/main.mts
//   DRY_RUN=1 npx tsx .sandcastle/main.mts      (print the next issue, run no agent)
//   SKIP_ISSUES=12,14 npx tsx .sandcastle/main.mts

import * as sandcastle from "@ai-hero/sandcastle";
import { podman } from "@ai-hero/sandcastle/sandboxes/podman";
import { execFileSync, spawnSync } from "node:child_process";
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
const MODEL_FILE = process.env.MODEL_FILE ?? "/tmp/e1003-firmware-loop.model";

// Project-specific settings. Edit .sandcastle/checks.json, not this file.
interface Config { setup: string; checks: [string, string][] }
const CONFIG: Config = JSON.parse(readFileSync(".sandcastle/checks.json", "utf8"));
const CHECK_NAMES = CONFIG.checks.map(([, cmd]) => `\`${cmd}\``).join(", ");

type RunOptions = Omit<Parameters<sandcastle.Sandbox["run"]>[0], "agent">;

const AGENTS = [
  { label: `Claude Code (${CLAUDE_MODEL})`, make: () => sandcastle.claudeCode(CLAUDE_MODEL) },
  { label: `Cursor CLI (${COMPOSER_MODEL})`, make: () => sandcastle.cursor(COMPOSER_MODEL) },
  { label: `Cursor CLI (${GROK_MODEL})`, make: () => sandcastle.cursor(GROK_MODEL) },
];
let agentIndex = 0;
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
    if (pauses >= MAX_PAUSES) throw new Error(`All agents stalled ${MAX_PAUSES + 1} times. Last error: ${failure}`);
    pauses++;
    console.log(`All agents stalled. Pause ${PAUSE_MINUTES} min (pause ${pauses}/${MAX_PAUSES}).`);
    await new Promise((r) => setTimeout(r, PAUSE_MINUTES * 60_000));
    setAgent(0, "retry after pause");
  }
}

const LABEL = "Sandcastle";
// Issues to skip, for example issues that must change .github/ (GH_TOKEN has no Workflows permission).
const SKIP = new Set((process.env.SKIP_ISSUES ?? "").split(",").filter(Boolean).map(Number));

const hooks = {
  sandbox: {
    onSandboxReady: [
      { command: `${CONFIG.setup} || true` },
    ],
  },
};

// The project token cannot read GitHub Actions. Read runs with the default gh login of the box.
const RUN_ENV = Object.fromEntries(Object.entries(process.env).filter(([k]) => k !== "GH_TOKEN" && k !== "GITHUB_TOKEN"));
const REPO = process.env.REPO ?? "tomiwu/e1003-firmware";
function ghRun(args: string[]) {
  return spawnSync("gh", [...args, "-R", REPO], { encoding: "utf8", env: RUN_ENV, maxBuffer: 64 * 1024 * 1024 });
}

function sh(cmd: string, args: string[]): string {
  return execFileSync(cmd, args, { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] }).trim();
}

interface Issue { number: number; title: string; body: string; labels: { name: string }[] }

// Priority from labels. An issue without a priority label is medium.
const PRIORITY: Record<string, number> = {
  "priority: critical": 0, "priority: high": 1, "priority: medium": 2, "priority: low": 3,
};
function priority(issue: Issue): number {
  const values = issue.labels.map((l) => PRIORITY[l.name]).filter((v) => v !== undefined);
  return values.length ? Math.min(...values) : PRIORITY["priority: medium"];
}

function nextIssue(merged: Set<number>): Issue | undefined {
  const open: Issue[] = JSON.parse(
    sh("gh", ["issue", "list", "--state", "open", "--label", LABEL, "--limit", "100", "--json", "number,title,body,labels"]),
  );
  // A blocker is any open issue (also issues without the Sandcastle label, for example hardware issues).
  const allOpen: number[] = JSON.parse(sh("gh", ["issue", "list", "--state", "open", "--limit", "500", "--json", "number", "--jq", "[.[].number]"]));
  const openNumbers = new Set(allOpen.filter((n) => !merged.has(n)));
  const NEVER = new Set(["hardware", "needs-validation"]);
  open.splice(0, open.length, ...open.filter((i) => !merged.has(i.number) && !SKIP.has(i.number)
    && !i.labels.some((l) => NEVER.has(l.name))));
  const ready = open.filter((i) => {
    const blockers = [...i.body.matchAll(/Blocked by\s+((?:#\d+[\s,and]*)+)/gi)]
      .flatMap((m) => [...m[1].matchAll(/#(\d+)/g)].map((n) => Number(n[1])));
    return blockers.every((b) => !openNumbers.has(b));
  });
  // Highest priority first, then lowest number. The loop reads the labels again before each iteration.
  ready.sort((a, b) => priority(a) - priority(b) || a.number - b.number);
  if (open.length && !ready.length) console.log("All open issues are blocked.");
  // The issue list can be stale just after a merge. Check the state of the issue again.
  return ready.find((i) => sh("gh", ["issue", "view", String(i.number), "--json", "state", "--jq", ".state"]) === "OPEN");
}

// Collect the last lines of the log of each failed CI job of a PR.
function failedCiLog(url: string): string {
  const sha = spawnSync("gh", ["pr", "view", url, "--json", "headRefOid", "--jq", ".headRefOid"], { encoding: "utf8" }).stdout.trim();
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


// The project token cannot read check rollups. Read the job checks with the default gh login of the box.
// IGNORE_CHECKS: jobs that may fail for a known reason (default: privacy, until the secret E1003_PRIVACY_NAMES exists).
const IGNORE_CHECKS = new Set((process.env.IGNORE_CHECKS ?? "privacy").split(",").filter(Boolean));
function ciState(url: string): "none" | "pending" | "success" | "failure" {
  const out = spawnSync("gh", ["pr", "checks", url, "--json", "name,bucket"], { encoding: "utf8", env: RUN_ENV }).stdout;
  let checks: { name: string; bucket: string }[] = [];
  try { checks = JSON.parse(out || "[]"); } catch { return "pending"; }
  checks = checks.filter((c) => !IGNORE_CHECKS.has(c.name));
  if (checks.length === 0) return "none";
  if (checks.some((c) => c.bucket === "fail" || c.bucket === "cancel")) return "failure";
  if (checks.some((c) => c.bucket === "pending")) return "pending";
  return "success";
}
async function waitCi(url: string): Promise<boolean> {
  for (let i = 0; i < 120; i++) {
    const st = ciState(url);
    if (st === "success") return true;
    if (st === "failure") return false;
    await new Promise((r) => setTimeout(r, 15_000));
  }
  return false;
}

const merged = new Set<number>();
setAgent(Math.max(0, AGENTS.findIndex((a) => a.label.includes(process.env.START_MODEL ?? CLAUDE_MODEL))), "start");

for (let iteration = 1; iteration <= MAX_ITERATIONS; iteration++) {
  sh("git", ["checkout", "main"]);
  sh("git", ["pull", "--rebase", "origin", "main"]);
  let issue = nextIssue(merged);
  if (!issue) {
    // The issue list can be stale just after a merge. Wait and try again one time.
    await new Promise((r) => setTimeout(r, 30_000));
    issue = nextIssue(merged);
  }
  if (issue && merged.has(issue.number)) { console.log(`Issue #${issue.number} is already merged. Stopping.`); break; }
  if (!issue) { console.log("No ready issue. Stopping."); break; }
  console.log(`\n=== Iteration ${iteration}/${MAX_ITERATIONS}: issue #${issue.number} ${issue.title} ===\n`);

  // Resume an open PR for this issue (for example after CI failed in an earlier run).
  const existing = JSON.parse(sh("gh", ["pr", "list", "--state", "open", "--json", "url,headRefName"]))
    .find((p: { headRefName: string }) => p.headRefName.startsWith(`sandcastle/issue-${issue.number}-`));
  const branch: string = existing?.headRefName ?? `sandcastle/issue-${issue.number}-${Date.now()}`;
  const args = { PROJECT, ISSUE: String(issue.number), BRANCH: branch };
  let passed = Boolean(existing);
  if (existing) {
    console.log(`Resume the open PR ${existing.url}.`);
    spawnSync("git", ["fetch", "origin", branch]);
    spawnSync("git", ["branch", "-f", branch, `origin/${branch}`]);
  } else {
  const sandbox = await sandcastle.createSandbox({ branch, sandbox: podman({ imageName: IMAGE, mounts: MOUNTS }), hooks });
  try {
    const implement = await runPhase(sandbox, {
      name: "implementer", maxIterations: 1,
      promptFile: "./.sandcastle/implement-prompt.md", promptArgs: args,
    });
    if (!implement.commits.length) { console.log(`No commits for #${issue.number}. Stopping.`); break; }

    await runPhase(sandbox, {
      name: "reviewer", maxIterations: 1,
      promptFile: "./.sandcastle/review-prompt.md", promptArgs: args,
    });

    for (let attempt = 0; attempt <= MAX_FIX_ATTEMPTS; attempt++) {
      const result = await runChecks(sandbox);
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
    console.log(`Issue #${issue.number} cannot pass the checks. Stopping the loop.`);
    sh("gh", ["issue", "comment", String(issue.number), "--body",
      `Sandcastle stopped. The checks failed after ${MAX_FIX_ATTEMPTS} fix attempts. Branch: \`${branch}\`.`]);
    sh("git", ["push", "-f", "origin", branch]);
    process.exitCode = 1;
    break;
  }

  if (!existing) sh("git", ["push", "-f", "origin", branch]);
  const url: string = existing ? existing.url : sh("gh", ["pr", "create", "--base", "main", "--head", branch,
    "--title", issue.title,
    "--body", `This PR implements #${issue.number}.\n\n${sh("git", ["log", "--reverse", "--format=%B", `main..${branch}`])}\n\nThe local checks pass: ${CHECK_NAMES}.\n\nCloses #${issue.number}`]);
  console.log(`PR: ${url}`);
  // Merge only when all GitHub Actions checks on the PR pass.
  let hasChecks = false;
  for (let wait = 0; wait < 12 && !hasChecks; wait++) {
    await new Promise((r) => setTimeout(r, 15_000));
    hasChecks = ciState(url) !== "none";
  }
  if (!hasChecks) {
    console.log(`No CI checks started for ${url}. Do not merge. Stopping the loop.`);
    process.exitCode = 1;
    break;
  }
  // main can require the CI checks on an up-to-date branch. Update the branch and retry.
  let mergedOk = false;
  for (let attempt = 0; attempt <= MAX_FIX_ATTEMPTS && !mergedOk; attempt++) {
    spawnSync("gh", ["pr", "update-branch", url], { stdio: "inherit" });
    await new Promise((r) => setTimeout(r, 20_000));
    if (await waitCi(url)) {
      mergedOk = spawnSync("gh", ["pr", "merge", url, "--squash", "--delete-branch"], { stdio: "inherit" }).status === 0;
      continue;
    }
    if (attempt === MAX_FIX_ATTEMPTS) break;
    // CI failed. Give the CI log to the fixer agent, push the fix, and wait for CI again.
    console.log(`CI failed for ${url}. Run the fixer (attempt ${attempt + 1}).`);
    spawnSync("git", ["fetch", "origin", branch]);
    spawnSync("git", ["branch", "-f", branch, `origin/${branch}`]);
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
  if (!mergedOk) {
    console.log(`CI failed or the merge failed for ${url}. Do not merge. Stopping the loop.`);
    process.exitCode = 1;
    break;
  }
  const state = sh("gh", ["issue", "view", String(issue.number), "--json", "state", "--jq", ".state"]);
  if (state !== "CLOSED") sh("gh", ["issue", "close", String(issue.number), "--comment", `Merged in ${url}.`]);
  console.log(`Merged ${url}. Issue #${issue.number} is closed.`);
  spawnSync("git", ["branch", "-D", branch]);
  merged.add(issue.number);
}

console.log("\nAll done.");
