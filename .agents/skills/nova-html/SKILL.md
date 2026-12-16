---
name: nova-html
description: Use by default when the owner requests a Nova Protocol HTML design doc, designer handoff, report, or comparison. Build offline reports with accessible comparisons and keep proposed mocks separate from measured runtime evidence.
---

# Nova HTML

Start with [report.html](report.html), [report.css](report.css), and
[report.js](report.js). Read [presentation.md](presentation.md) for visual
provenance, capture rules, and the standalone build. The template's before and
after images are examples of report artwork, not game UI. Replace them and all
sample claims before delivery.

1. Name the review question and scope first. Use the readable article style for
   findings, controls, tables, decisions, limitations, and verification. Use
   Phosphor mock styling only inside the proposed game surface.
2. Label every game mock **Mock** and every actual game capture or observed run
   **Runtime evidence** where it appears, including beside each comparison.
   Label values **Measured**, **Proposed**, or **Fixture** near the value. A
   source audit is source evidence, not a run. Browser checks of a mock are not
   runtime verification. Do not mark a decision approved without owner approval.
3. For a game UI mock, start from the nearest real capture and inspect it. Keep
   that frame available as evidence and use matching crops for the comparison.
   Keep captured chrome, glyphs, spacing, and states where they still apply.
   If proof is missing, label the gap and show only the part under review. Do
   not invent a surrounding game shell to fill the gap.
4. Provide text equivalents for important visual differences, figure captions,
   and a compact evidence table that ties claims to artifacts. Use the native
   range and the static before/after figures from the template for matched
   views. Stack unmatched views instead of overlaying unrelated pixels.
5. Deliver a single self-contained HTML file. Inspect actual headless Chromium
   screenshots at a wide viewport and about 320 CSS px. Check Tab, arrows,
   Home and End on the range and the static comparison with JS disabled. Check
   overflow, readable captions and evidence, no external requests, and a
   standalone copy opened without its source folder. Report what passed, what
   was observed, and what remains unverified.
