# Documentation standards

- **Tutorial:** The [first-use guide](../user/USER_GUIDE.md) begins with a fresh fictional collection and leads to a visible result, restart and recovery. Keep prerequisites, commands, next steps and expected results together. Verify the README path from a clean setup.
- **How-to:** Put the user's goal in the heading. Start with the relevant screen or command and prerequisites. Use numbered, imperative steps and exact control labels. Put safety warnings before the action. Use synthetic paths and records.
- **Reference:** Keep the [Caskhead reference](../user/CASKHEAD.md) aligned with the parser, help text and rendered UI. Document defaults, conditional actions, GUI/CLI differences and failure behavior. Keep detailed output and data formats in their own reference pages with fields, schema/version, limits and examples.
- **Explanation:** Describe architecture boundaries, invariants and decisions in the architecture docs and ADRs; add rustdoc to public APIs. Preserve historical evidence and label design targets, qualification procedures and observed results distinctly.

Use relative links within this checkout, descriptive link text and sentence-case headings. Include screenshots only for real rendered UI, with synthetic data and meaningful alt text. Keep the screenshots and labels aligned with the candidate or identify the image as historical evidence. Never fabricate commands, screenshots, benchmark numbers or test results. Record platform limits and troubleshooting, and update affected documentation and the user-facing changelog in feature PRs.
