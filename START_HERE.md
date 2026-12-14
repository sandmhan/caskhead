# Bootstrap instructions for the owner
Extract into an empty repository, review charter and MIT copyright attribution, initialize main and develop, push to your GitHub repository, configure rulesets and private vulnerability reporting. Do not activate workflow templates until phase 00 builds exist. Give the development agent this prompt:

> Read AGENTS.md, docs/PROJECT_CHARTER.md, docs/PRODUCT_REQUIREMENTS.md and docs/phases/00_FOUNDATION.md. Inspect the repository. Create a phase 00 issue plan with acceptance tests, then implement the first approved vertical slice on a feature branch from develop. Verify actual commands, record evidence and open a PR; do not merge or publish. Use Rust architecture ADR 0001. Escalate blockers and material deviations.

No application, lockfiles, Nix flake or Dockerfile is supplied yet: these are phase 00 implementation deliverables, not fake runnable scaffolding. Workflow examples are inactive and untested. No GitHub repository was created.
