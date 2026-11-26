// Loop events webhook (blueprint v0.2, A5.1, issue #325).
// The orchestrator sends one POST for each important event to LOOP_WEBHOOK_URL with the header
// `Authorization: Bearer LOOP_WEBHOOK_KEY`. The body has no log tails and no secrets.
// A failed POST never stops the loop: try/catch, 20 s timeout, skip when the URL or the key is missing.
// Self-test: `npx tsx .sandcastle/loop-events-test.mts`.
import { readFileSync } from "node:fs";

export type LoopEvent = "pr_opened" | "ci_failed" | "loop_idle" | "loop_crashed" | "done";

export interface EventBody {
  source: "sandcastle-loop";
  project: string;
  event: LoopEvent;
  issue?: number;
  pr?: number;
  at: string;
}

export interface WebhookConfig { url: string; key: string }

export const POST_TIMEOUT_MS = 20_000;

// The JSON body. Only the allowed fields: an unknown field cannot carry a secret or a log tail.
export function eventBody(project: string, event: LoopEvent, ref: { issue?: number | null; pr?: number | null }, nowMs: number): EventBody {
  const body: EventBody = { source: "sandcastle-loop", project, event, at: new Date(nowMs).toISOString() };
  if (Number.isInteger(ref.issue) && (ref.issue ?? 0) > 0) body.issue = ref.issue as number;
  if (Number.isInteger(ref.pr) && (ref.pr ?? 0) > 0) body.pr = ref.pr as number;
  return body;
}

// The value of KEY in a dotenv text ("" when it is missing). Quotes around the value are removed.
export function envValue(text: string, key: string): string {
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const m = line.match(/^(?:export\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.*)$/);
    if (m && m[1] === key) return m[2].trim().replace(/^(['"])(.*)\1$/, "$2");
  }
  return "";
}

// URL and key from the environment first, then from the env file. Undefined when one is missing.
export function webhookConfig(env: NodeJS.ProcessEnv, envFileText: string): WebhookConfig | undefined {
  const url = env.LOOP_WEBHOOK_URL || envValue(envFileText, "LOOP_WEBHOOK_URL");
  const key = env.LOOP_WEBHOOK_KEY || envValue(envFileText, "LOOP_WEBHOOK_KEY");
  if (!url || !key || !/^https?:\/\//.test(url)) return undefined;
  return { url, key };
}

// loop_idle one time per idle streak. Returns true when this idle cycle must send the event.
export class IdleEdge {
  private inStreak = false;
  idle(): boolean { const first = !this.inStreak; this.inStreak = true; return first; }
  busy(): void { this.inStreak = false; }
}

// ci_failed one time per PR and reason kind. The awaiting-ci sweep repeats the same failure every cycle.
export class OnceSet {
  private seen = new Set<string>();
  first(key: string): boolean { if (this.seen.has(key)) return false; this.seen.add(key); return true; }
}

// The reason kind of a ci_failed event (the dedupe key part).
export type CiFailKind = "red" | "env" | "rebase" | "no-fix-commit";

type Fetch = (url: string, init: { method: string; headers: Record<string, string>; body: string; signal: AbortSignal }) => Promise<{ status: number }>;

// Sends one event. Never throws. The log line has only the event and the HTTP status.
export async function postEvent(
  cfg: WebhookConfig | undefined, body: EventBody, log: (line: string) => void = console.log, doFetch: Fetch = fetch as unknown as Fetch,
): Promise<boolean> {
  if (!cfg) return false;
  try {
    const r = await doFetch(cfg.url, {
      method: "POST",
      headers: { Authorization: `Bearer ${cfg.key}`, "Content-Type": "application/json" },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(POST_TIMEOUT_MS),
    });
    log(`Loop event ${body.event}: HTTP ${r.status}.`);
    return r.status >= 200 && r.status < 300;
  } catch (e) {
    log(`Loop event ${body.event}: POST failed (${`${(e as Error)?.name ?? "error"}`.slice(0, 40)}).`);
    return false;
  }
}

// Reads the gitignored env file. "" when it does not exist.
export function readEnvFile(path: string): string {
  try { return readFileSync(path, "utf8"); } catch { return ""; }
}
