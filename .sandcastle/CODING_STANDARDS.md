# Coding standards for the Sandcastle agents

The reviewer agent loads this file. Keep it short. Put the full rules in `standards/rust.md`.

- Language: Rust. Full rules: `standards/rust.md`.
- CRAP limit: every unit has a CRAP score less than 4 (see docs/REVIEW-architecture.md: the PRD uses 80 % line coverage; CRAP gate is an open question) (crap4s and the e1003 calendar use 4, automations uses 6).
- Write all code, comments and commit messages in English, ASD-STE100.
- Tests do not use the network. Use fakes.
- No secrets and no personal data. Fixtures use invented data only.
- Do not add a dependency if the platform can do the task.
