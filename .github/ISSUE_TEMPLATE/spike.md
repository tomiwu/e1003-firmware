---
name: Spike or hardware check
about: Measure or test something. Use the `hardware` label when it needs a real device.
title: "Spike: <question>"
labels: ["needs-validation", "priority: medium"]
---

## Question
<What must we know?>

## Method
- <Steps and measurements>

## Done when
- [ ] The result and the numbers are in a comment on this issue.
- [ ] The PRD or a follow-up issue records the decision.

Add the label `hardware` if the spike needs the real device. The loop does not take `hardware` issues; do them by hand with tomiwu.

## Verification

Every named feature or measurement that this spike produces must be verifiable. Fill all three items.

- (a) Automated test: <name the test, or write "none yet — decision in a follow-up issue" if this spike only records numbers>
- (b) Show on the device: for UI, an e1003-sim tap or fixture, or the test-pattern build (#72) in a device-queue slot; for a hardware spike, the steps in Method above on the real device
- (c) Photo: via the device queue (the coordinator takes the photo for later review)
