// Prompt size guard for agents that take the prompt as a command-line argument (Cursor CLI print mode).
// Sandcastle 0.12 refuses a Cursor prompt above 120 KiB (argv limit). Issue #143 (2026-11-11 22:38):
// the reviewer prompt had the full branch diff inline and was 162931 bytes, so all agents stalled.
//
// Rules:
//   1. The prompt files write large context (diff, issue JSON) to files in `.sandcastle/context/`
//      in the worktree and inline only a capped part. That directory has its own `.gitignore` (`*`),
//      so git never commits it.
//   2. fitPrompt() is the hard guard. It measures the final prompt in UTF-8 bytes. If the prompt is
//      over the limit, it trims the largest inline block first (between INLINE_START and INLINE_END
//      markers) and adds the note "full content in <file>". If no block is left, it trims the middle.

export const PROMPT_MAX_BYTES = Number(process.env.E1003_PROMPT_MAX_BYTES ?? "100000");
export const CONTEXT_DIR = ".sandcastle/context";

// An inline block in a prompt file: <!-- inline-start: <file> --> ... <!-- inline-end -->
const INLINE_RX = /<!-- inline-start: ([^\n]+?) -->\n?([\s\S]*?)<!-- inline-end -->/g;

export const bytes = (s: string) => Buffer.byteLength(s, "utf8");

// Cut a string to at most `max` UTF-8 bytes on a character boundary.
export function cutBytes(s: string, max: number): string {
  if (max <= 0) return "";
  if (bytes(s) <= max) return s;
  return Buffer.from(s, "utf8").subarray(0, max).toString("utf8").replace(/\uFFFD+$/, "");
}

export interface FitResult { prompt: string; before: number; after: number; trimmed: string[] }

function note(cut: number, file: string): string {
  return `\n\n[Prompt size guard: ${cut} bytes trimmed here. The full content is in ${file}. Read that file.]\n`;
}

// Trim the largest inline block so that the prompt loses `excess` bytes. Returns undefined when no block can shrink.
function trimLargestBlock(prompt: string, excess: number): { prompt: string; file: string } | undefined {
  const blocks = [...prompt.matchAll(INLINE_RX)].filter((m) => bytes(m[2]) > 0);
  if (!blocks.length) return undefined;
  const m = blocks.reduce((a, b) => (bytes(b[2]) > bytes(a[2]) ? b : a));
  const file = m[1];
  const body = m[2];
  const keep = Math.max(0, bytes(body) - excess - 200);
  const kept = cutBytes(body, keep);
  const replaced = `<!-- inline-start: ${file} -->\n${kept}${note(bytes(body) - bytes(kept), file)}<!-- inline-end -->`;
  const start = m.index ?? 0;
  return { prompt: prompt.slice(0, start) + replaced + prompt.slice(start + m[0].length), file };
}

// Last resort: keep the head and the tail, cut the middle.
function trimMiddle(prompt: string, max: number): string {
  const msg = note(0, `the files in ${CONTEXT_DIR}/`);
  const room = Math.max(0, max - bytes(msg) - 64);
  const head = cutBytes(prompt, Math.floor(room * 0.7));
  const tailBytes = Math.floor(room * 0.3);
  const buf = Buffer.from(prompt, "utf8");
  const tail = buf.subarray(Math.max(0, buf.length - tailBytes)).toString("utf8").replace(/^\uFFFD+/, "");
  const cut = bytes(prompt) - bytes(head) - bytes(tail);
  return head + note(cut, `the files in ${CONTEXT_DIR}/`) + tail;
}

export function fitPrompt(prompt: string, max = PROMPT_MAX_BYTES): FitResult {
  const before = bytes(prompt);
  const trimmed: string[] = [];
  let out = prompt;
  for (let i = 0; i < 20 && bytes(out) > max; i++) {
    const r = trimLargestBlock(out, bytes(out) - max);
    if (!r || r.prompt === out) break;
    out = r.prompt;
    trimmed.push(r.file);
  }
  if (bytes(out) > max) { out = trimMiddle(out, max); trimmed.push("middle"); }
  return { prompt: out, before, after: bytes(out), trimmed };
}

// Wrap an agent provider so that every print-mode prompt goes through fitPrompt().
// Use it for every provider that puts the prompt in argv (Cursor CLI). Harmless for stdin providers.
export function guardPrompt<T extends { buildPrintCommand: (o: any) => any }>(provider: T, label: string, log = console.log): T {
  return {
    ...provider,
    buildPrintCommand(options: { prompt: string }) {
      const fit = fitPrompt(options.prompt);
      if (fit.trimmed.length) log(`Prompt size guard (${label}): ${fit.before} -> ${fit.after} bytes (max ${PROMPT_MAX_BYTES}); trimmed: ${fit.trimmed.join(", ")}.`);
      return provider.buildPrintCommand({ ...options, prompt: fit.prompt });
    },
  };
}
