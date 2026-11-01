# Files copied from the template repo

Source: `tomiwu/project-blueprint`, local clone `/workspace/project-blueprint`, commit b9f94f6. The box GH_TOKEN cannot read the private template through `gh api` (HTTP 404), so the local clone was used.

| Template file | Copied | Note |
|---|---|---|
| AGENTS.md | yes | Process rules only (R14). |
| docs/WORKFLOW.md, docs/PRD-template.md | yes | Reference. |
| .github/ISSUE_TEMPLATE/* | yes | |
| .github/workflows/ci.yml | yes, as skeleton | Steps fail on purpose. Issue 001 fills them for Rust (ADR 0009). |
| .github/workflows/issue-trigger.yml | yes | Optional webhook. |
| .sandcastle/* | yes | CODING_STANDARDS.md filled for Rust. Containerfile: issue 001 adds the Rust and esp toolchain. |
| package.json, scripts/crap.sh, create-labels.sh, start-loop.sh | yes | crap.sh is a stub; issue 001 decides the gate. |
| standards/rust.md | merged | With the former docs/CODING_STANDARDS.md. |
| standards/scala.md, python.md, typescript.md, cpp-esphome.md, README.md | no | Not Rust. |
| README.md | no | This repo has its own README. |
