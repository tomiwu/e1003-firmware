// Unit tests for loop-events.mts. No network. Run: npx tsx .sandcastle/loop-events-test.mts
import { eventBody, envValue, IdleEdge, OnceSet, postEvent, webhookConfig } from "./loop-events.mts";

let fails = 0;
const check = (name: string, ok: boolean, detail = "") => {
  if (ok) console.log(`ok   ${name}`);
  else { console.log(`FAIL ${name}${detail ? `: ${detail}` : ""}`); fails++; }
};

const now = Date.UTC(2026, 10, 26, 8, 0);
const b = eventBody("e1003-firmware", "pr_opened", { issue: 325, pr: 326 }, now);
check("body: all fields", JSON.stringify(b) === '{"source":"sandcastle-loop","project":"e1003-firmware","event":"pr_opened","at":"2026-11-26T08:00:00.000Z","issue":325,"pr":326}', JSON.stringify(b));
const idle = eventBody("p", "loop_idle", { issue: null }, now);
check("body: no issue and no pr when null", !("issue" in idle) && !("pr" in idle), JSON.stringify(idle));
check("body: only allowed keys", Object.keys(b).every((k) => ["source", "project", "event", "issue", "pr", "at"].includes(k)));

const envText = "# c\nGH_TOKEN=x\nLOOP_WEBHOOK_URL=\"https://hook.example/a\"\nexport LOOP_WEBHOOK_KEY='k1'\n";
check("env: quoted value", envValue(envText, "LOOP_WEBHOOK_URL") === "https://hook.example/a");
check("env: export and single quotes", envValue(envText, "LOOP_WEBHOOK_KEY") === "k1");
check("env: missing key", envValue(envText, "NOPE") === "");
check("config: from file", webhookConfig({}, envText)?.key === "k1");
check("config: env wins", webhookConfig({ LOOP_WEBHOOK_URL: "https://e.example/b", LOOP_WEBHOOK_KEY: "k2" }, envText)?.url === "https://e.example/b");
check("config: missing key -> skip", webhookConfig({}, "LOOP_WEBHOOK_URL=https://x.example\n") === undefined);
check("config: not http -> skip", webhookConfig({ LOOP_WEBHOOK_URL: "file:///etc", LOOP_WEBHOOK_KEY: "k" }, "") === undefined);

const edge = new IdleEdge();
const seq = [edge.idle(), edge.idle(), edge.idle()];
edge.busy();
seq.push(edge.idle(), edge.idle());
check("idle: one event per streak", JSON.stringify(seq) === "[true,false,false,true,false]", JSON.stringify(seq));

const once = new OnceSet();
check("ci_failed: first time", once.first("322:rebase"));
check("ci_failed: same key again -> no", !once.first("322:rebase"));
check("ci_failed: other kind -> yes", once.first("322:red"));

const logs: string[] = [];
let seen: { url: string; headers: Record<string, string>; body: string; signal: AbortSignal } | undefined;
const okFetch = async (url: string, init: { method: string; headers: Record<string, string>; body: string; signal: AbortSignal }) => { seen = { url, ...init }; return { status: 204 }; };
const sent = await postEvent({ url: "https://hook.example/a", key: "secret-key" }, b, (l) => logs.push(l), okFetch);
check("post: 2xx -> true", sent === true);
check("post: one bearer header", seen?.headers.Authorization === "Bearer secret-key" && Object.keys(seen.headers).filter((h) => /auth/i.test(h)).length === 1);
check("post: body is the event", seen?.body === JSON.stringify(b));
check("post: has a timeout signal", seen?.signal instanceof AbortSignal);
check("post: log has no key", logs.every((l) => !l.includes("secret-key")), logs.join(" | "));
const failed = await postEvent({ url: "https://hook.example/a", key: "secret-key" }, b, (l) => logs.push(l), async () => { throw new Error("secret-key boom"); });
check("post: error -> false, no throw", failed === false);
check("post: error log has no key", logs.every((l) => !l.includes("secret-key")), logs.join(" | "));
check("post: no config -> skip", (await postEvent(undefined, b, (l) => logs.push(l), okFetch)) === false);

if (fails) { console.log(`\n${fails} loop-events test(s) failed.`); process.exit(1); }
console.log("\nAll loop-events tests passed.");
