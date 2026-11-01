# Environment check (A0.2)

Date: 2026-11-01 (Europe/Warsaw). Machine: shared box. Language: ASD-STE100.
Note: `~/.cargo/bin` is not on the default PATH of the box shell. Add it (`export PATH=$HOME/.cargo/bin:$PATH`) before you use rustup or cargo tools. `/usr/bin/cargo` is an old system cargo 1.85.1; do not use it.

| Tool | Version | Result |
|---|---|---|
| Free disk on / | 49G free of 128G | OK (>= 20 GB) |
| Podman graph driver | overlay | OK |
| podman | 5.4.2 | OK |
| git | 2.47.3 | OK |
| gh | 2.103.0, logged in as tomiwu (box GH_TOKEN) | OK (read-only token: cannot create repo, cannot read private repo tomiwu/project-blueprint, 404) |
| node | v20.19.2 | OK |
| npx tsx | 4.23.15 | OK |
| @ai-hero/sandcastle | 0.12.0 global; newest on npm 0.12.0 | OK |
| Claude Code CLI | 2.1.197 | OK |
| CLAUDE_CODE_OAUTH_TOKEN | set in the box environment (presence checked only) | OK |
| Second-model reviewer (Claude Opus) | through Claude Code CLI | see docs/REVIEW-architecture.md |
| Cursor CLI (optional) | cursor-agent present | OK |
| mermaid-cli (mmdc) | 12.0.0 | OK |
| Browser for mmdc | /usr/bin/google-chrome; needs `PUPPETEER_EXECUTABLE_PATH=/usr/bin/google-chrome` and puppeteer arg `--no-sandbox`, else mmdc fails | OK (with env var) |
| Matt Pocock skills | /workspace/mattpocock-skills, git pull: up to date | OK |
| rustup | 1.29.2 | OK |
| Host Rust (stable) | cargo 1.99.1, rustc 1.99.x | OK |
| esp toolchain | rustc 1.97.0-nightly (esp fork, 2026-07-08) | OK |
| espup | 0.19.0 (installed today) | OK |
| espflash / cargo-espflash | 4.7.0 / 4.7.0 (installed today) | OK |
| ldproxy | installed today | OK |
| cargo-deny | 0.20.2 (installed today) | OK |
| cargo-llvm-cov | 0.9.1 (installed today) | OK |
| cargo-audit | 0.22.2 (installed today) | OK |
| GitHub PAT for tomiwu/e1003-firmware | not available | FAIL (needs Tomasz, masked field GH_PAT_E1003_FIRMWARE) |

Installs used `cargo binstall` (cargo installs only). No apt. No Podman image was deleted or pruned.
