---
name: Vertical slice
about: One small change that goes through all layers and can merge alone.
title: "<Area>: <what the slice does>"
labels: ["needs-validation", "priority: medium"]
---

## Goal
<One or two sentences. What changes for the user or the system.>

Blocked by #<N>
<Remove this line if nothing blocks the issue. The loop reads "Blocked by #N".>

## Scope
- <Item>
- <Item>

## Out of scope
- <Item>

## Acceptance criteria
- [ ] <Observable result with a test>
- [ ] Tests for the new behaviour. Tests do not use the network.
- [ ] All CI jobs pass: `format`, `lint`, `test`, `crap` (every unit CRAP < limit), `secrets`.
- [ ] No new dependency without a reason in the PR.

## Verification

Every named feature must be verifiable. Fill all three items.

- (a) Automated test: <name the test, fixture or snapshot>
- (b) Show on the device: for UI, an e1003-sim tap or fixture, or the test-pattern build (#72) in a device-queue slot; for other features, the host or firmware test that shows the behaviour, or a device-queue slot when it needs the panel
- (c) Photo: via the device queue (the coordinator takes the photo for later review)
