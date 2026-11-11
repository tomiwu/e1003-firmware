// Self-test: build the agent prompts for one issue the same way Sandcastle does, and print their byte sizes.
// It substitutes {{KEY}} arguments, runs each !`command` with sh in the issue worktree, and applies fitPrompt().
// Exit 1 when a final prompt is over PROMPT_MAX_BYTES.
//
// Usage (from the repo root):
//   ISSUE=143 BRANCH=sandcastle/issue-143-1794432099596 WORKTREE=.sandcastle/worktrees/sandcastle-issue-143-1794432099596 \
//     npx tsx .sandcastle/prompt-size-test.mts
//   PROMPT_DIR=<dir with old prompt files> ... : measure other prompt files (for example the old ones).
// The implementer prompt runs `gh issue view`: GH_TOKEN must be set in the environment. Never prints a token.
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { bytes, fitPrompt, PROMPT_MAX_BYTES } from "./prompt-fit.mts";

const ISSUE = process.env.ISSUE ?? "143";
const BRANCH = process.env.BRANCH ?? "";
const WORKTREE = resolve(process.env.WORKTREE ?? ".");
const PROMPT_DIR = resolve(process.env.PROMPT_DIR ?? ".sandcastle");
const TARGET = process.env.TARGET_BRANCH ?? "main";
const CLI_LIMIT = 120 * 1024;

const args: Record<string, string> = {
  PROJECT: process.env.PROJECT ?? "e1003-firmware", ISSUE, BRANCH, SOURCE_BRANCH: BRANCH, TARGET_BRANCH: TARGET,
  CHECK_LOG: "x".repeat(12000),
};

function expand(text: string): string {
  const sub = text.replace(/\{\{(\w+)\}\}/g, (_, k: string) => args[k] ?? `{{${k}}}`);
  return sub.replace(/!`([^`]+)`/g, (_, cmd: string) => {
    const r = spawnSync("sh", ["-c", cmd], { cwd: WORKTREE, encoding: "utf8", maxBuffer: 256 * 1024 * 1024 });
    if (r.status !== 0) throw new Error(`Command failed (${r.status}): ${cmd.slice(0, 120)}: ${(r.stderr ?? "").slice(0, 300)}`);
    return r.stdout;
  });
}

let fails = 0;
for (const name of ["implement-prompt.md", "review-prompt.md", "fix-prompt.md"]) {
  const raw = expand(readFileSync(join(PROMPT_DIR, name), "utf8"));
  const fit = fitPrompt(raw);
  const ok = fit.after <= PROMPT_MAX_BYTES && fit.after <= CLI_LIMIT;
  if (!ok) fails++;
  console.log(`${ok ? "ok  " : "FAIL"} ${name.padEnd(20)} expanded ${String(bytes(raw)).padStart(7)} bytes, final ${String(fit.after).padStart(7)} bytes (max ${PROMPT_MAX_BYTES}, CLI ${CLI_LIMIT})${fit.trimmed.length ? `, guard trimmed: ${fit.trimmed.join(", ")}` : ""}`);
}
console.log(fails ? `${fails} prompt(s) over the limit.` : "All prompts are under the limit.");
process.exit(fails ? 1 : 0);
