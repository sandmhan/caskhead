# Contributing to Caskhead

Start with the [current Alpha reference](docs/user/CASKHEAD.md), [requirements](docs/PRODUCT_REQUIREMENTS.md), and [acceptance dashboard](docs/ACCEPTANCE.md). Read [AGENTS.md](AGENTS.md), the [delivery procedure](docs/development/AGENT_WORKFLOW.md), and the [engineering standards](docs/development/ENGINEERING_STANDARDS.md) before making changes.

1. Discuss the change in the [issue tracker](https://github.com/sandmhan/caskhead/issues). For a bug, include the revision, operating system, expected behavior and steps using fictional records. For vulnerabilities, use the [private reporting policy](SECURITY.md), not a public issue.
2. Work on a branch from `develop` using the [Git workflow](docs/development/GIT_WORKFLOW.md). From a checkout, enter the [locked Nix development shell](docs/user/INSTALLATION.md#development). Nix supplies the build and test tools. Compose checks also need a usable host Docker daemon; native graphical checks need a desktop session.
3. Add a regression test and run the relevant checks. Before review, run the applicable locked formatting, Clippy, Rust and JavaScript checks in [CI/CD](docs/development/CI_CD.md). Document exactly what you ran and what remains unverified. Simulated browser checks are not physical phone, graphical installer or accessibility qualification.
4. Update the affected [user and developer documentation](docs/development/DOCUMENTATION_STANDARDS.md), changelog and requirement evidence. Use the independent review and PR procedure; do not push directly to `develop` or `main`. Owner approval is for release or scope, security and breaking-format decisions, not a substitute for routine independent review.

Keep credentials, personal records, recovery ZIPs, generated databases and unsanitized logs out of Git and reports.
