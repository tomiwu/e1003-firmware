# TASK

Review the code changes on branch `{{BRANCH}}` and improve code clarity, consistency, and maintainability while preserving exact functionality.

# CONTEXT

## Branch diff

The host writes the full branch diff to `.sandcastle/context/review-diff.patch` in this worktree. Git ignores that directory. Read the full diff from that file. Below are the diff summary and the first part of the diff only.

<!-- inline-start: .sandcastle/context/review-diff.patch -->
!`mkdir -p .sandcastle/context && printf '*\n' > .sandcastle/context/.gitignore && git diff {{TARGET_BRANCH}}...{{BRANCH}} > .sandcastle/context/review-diff.patch && echo "Full diff: .sandcastle/context/review-diff.patch ($(wc -c < .sandcastle/context/review-diff.patch) bytes)." && git diff --stat=160 {{TARGET_BRANCH}}...{{BRANCH}} | tail -n 80 | head -c 12000 && echo && git diff {{TARGET_BRANCH}}...{{BRANCH}} | head -c 40000 && echo && echo "[End of the inline part. If the diff is longer, read the rest in .sandcastle/context/review-diff.patch.]"`
<!-- inline-end -->

## Commits on this branch

!`git log {{TARGET_BRANCH}}..{{BRANCH}} --oneline`

# REVIEW PROCESS

1. **Understand the change**: Read the full diff in `.sandcastle/context/review-diff.patch` and the commits above to understand the intent.

2. **Analyze for improvements**: Look for opportunities to:
   - Reduce unnecessary complexity and nesting
   - Eliminate redundant code and abstractions
   - Improve readability through clear variable and function names
   - Consolidate related logic
   - Remove unnecessary comments that describe obvious code
   - Avoid nested ternary operators - prefer switch statements or if/else chains
   - Choose clarity over brevity - explicit code is often better than overly compact code

3. **Check correctness**:
   - Does the implementation match the intent? Are edge cases handled?
   - Are new/changed behaviours covered by tests?
   - Does a commit message contain a `## Verification` section with (a) an automated test, (b) a way to show the feature on the device, and (c) a photo via the device queue? If the section is missing, add it in a new commit. Do not invent a test that does not exist.
   - Are there unsafe casts, `asInstanceOf`, `null`, `Any`, or unchecked assumptions?
   - Does the change introduce injection vulnerabilities, credential leaks, or other security issues?

   - **Reject the change** if it breaks a rule in `standards/<language>.md` or in `.sandcastle/CODING_STANDARDS.md`. Fix the violation, or write the reason in the commit message.

4. **Maintain balance**: Avoid over-simplification that could:
   - Reduce code clarity or maintainability
   - Create overly clever solutions that are hard to understand
   - Combine too many concerns into single functions or components
   - Remove helpful abstractions that improve code organization
   - Make the code harder to debug or extend

5. **Follow docs/PRD.md** (the project spec).

6. **Apply project standards**: Follow the coding standards in @.sandcastle/CODING_STANDARDS.md and in `standards/` for the project language. `standards/` has priority.

7. **Preserve functionality**: Never change what the code does - only how it does it. All original features, outputs, and behaviors must remain intact.

# RULES

- Every unit must have a CRAP score less than the project limit (see `.sandcastle/CODING_STANDARDS.md`). Make methods small and well tested.
- Do not push. Do not open a PR. Do not close the issue.
- Do not edit `docs/PRD.md` or `.sandcastle/`. Do not commit `.sandcastle/context/`.
- Do not rename or remove the CI jobs that branch protection requires. Do not skip a CI step when a file is missing.
- Do not put a secret, token, password or personal data in code, tests, logs or commits.

# EXECUTION

If you find improvements to make:

1. Make the changes directly on this branch
2. Run the commands in `.sandcastle/checks.json` to make sure that nothing is broken
3. Commit describing the refinements. Write the commit message in English, in ASD-STE100 Simplified Technical English.

If the code is already clean and well-structured, do nothing.

Once complete, output <promise>COMPLETE</promise>.
