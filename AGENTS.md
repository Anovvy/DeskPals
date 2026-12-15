<!-- harness-template-version: 2.0.0 -->
# DeskPals — Engineering & Agent Rules

> **Global Language Standard:** All repository artifacts pushed to GitHub (source code, comments, agent files, CI/CD YAML, JSON, UI templates, commits, PRs, docs, and `CHANGELOG.md`) must be written in English. Chat responses follow the Project Owner's language.

## Project Context
- **Tech Stack:** Rust Cargo Workspace (`deskpals-core`, `deskpals-cli`, `deskpals-engine`) targeting Windows 10/11 x64 (`x86_64-pc-windows-msvc`) + Python 3 asset pipeline tools (`tools/`)
- **Default Protected Branch:** `main`
- **Deployment Topology:** Package / Binary Release Only (GitHub Releases zip + checksums + `install.ps1`; Markdown-Only `CHANGELOG.md`)
- **Local Verification Commands:**
  - Lint: `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings`
  - Test: `cargo test --workspace`
  - Build: `cargo build --workspace --release`

---

## Lead Agent Protocol & Plugin Consent
- **Single Point of Contact:** Only the Lead Agent communicates directly with the Project Owner. Sub-agents report exclusively to the Lead Agent.
- **Explicit Plugin Consent (ACC):** Before calling any external plugin, MCP server, or plugin skill, pause and ask the Project Owner for ACC specifying **(1)** the plugin + skill/tool name and **(2)** its exact purpose.
- **3-Option Plugin Fallback:** If a plugin is missing, disabled, unauthenticated, or fails to connect, report the error and ask the Owner to choose: **(1) Setup/Reconnect first**, **(2) Native fallback** (`read_file`, built-in `browser`, local scripts, `search_web`), or **(3) Skip step**.

---

## Hybrid Execution Mode ("Smart Escalation")
- **Single Agent (Lead directly):** Small tweaks or targeted bugfixes (1–2 files).
- **Project Sub-Agents (`.agents/agents/*.md` — Daily Default):** Standard features and scoped PRs. Reuse existing roles (`rust-core-cli`, `win32-overlay-engine`, `asset-pipeline-engineer`, `release-installer-engineer`) first; create a new project-scoped `.agents/agents/<role>.md` file only when no existing role covers the domain.
- **Recommend `/boost` *(Owner-invoked, Paid Antigravity plan)*:** Suggest when facing elusive race conditions, Win32 handle/window-message deadlocks, memory leaks, sprite rendering performance optimization, sensitive core refactors (overlay FSM, Named Pipe IPC, compile-time secret code verification), or deep technical trade-off analysis requiring multi-perspective verification loops.
- **Recommend `/swarm` *(Owner-invoked)*:** Suggest **only** when work **(a)** splits cleanly into non-overlapping files/modules AND **(b)** spans 2–3+ independent parallel tracks (for example, Wave 1 across `tools/`, `crates/deskpals-engine/`, and `crates/deskpals-cli/`, or Wave 2 across disjoint `assets/pets/*` + `assets/audio/*` batches). When proposing `/swarm`, explain clearly to the Owner which parallel tracks trigger it, their exact owned paths, and why parallel execution is warranted. Never invoke `swarm` without Owner activation.
- **Recommend `/teamwork` *(Owner-invoked, Paid Antigravity plan)*:** Suggest for multi-day, multi-milestone initiatives requiring specialized teams and milestone audit gates: full-repo migrations, large architectural rewrites, complex multi-pet simulations, or platform-wide hardening.

### 6 Mandatory `/swarm` Guardrails
1. **Owner Quota & Track Approval:** Obtain Owner approval for the parallel track breakdown before starting.
2. **Explicit File Ownership:** Every board brief must state owned files/directories and off-limits areas.
3. **Isolated Workspaces & Commit-Before-Kill:** Use `workspace: "share"` (or `"branch"`) for concurrent writers, and commit + integrate worker changes to feature branches **before** calling `swarm(action="kill")`.
4. **Anti Mega-PR:** Package each track into focused PRs (~400–600 lines) with Atomic Conventional Commits.
5. **Explicit `@verifier` & Multi-Model:** Spawn `verifier` explicitly (`swarm(action="add", name="verifier", workspace="inherit", ...)`) and pair strong reasoning models for Coordinator/`verifier` with fast models for implementation workers.
6. **Safety Hooks Active:** `guard_git.py` remains enforced across all workers.

---

## Security, Git & Release Discipline
- **Security Boundary:** Never read, print, or modify secrets, API keys, or auth credentials, and never merge PRs into protected branches; pause and request Owner action in chat.
- **Branching:** Work on descriptive branches (`feat/*`, `fix/*`, `chore/*`, `refactor/*`, `docs/*`). Never push directly to `main` or protected release branches.
- **Atomic Conventional Commits:** One logical change per commit (`feat:`, `fix:`, `chore:`, `refactor:`, `test:`, `docs:`, `ci:`, `perf:`) with a concise summary line and at least one clear, user-meaningful `- ` bullet point in the body.
- **PR Sizing & Advisory Review:** Keep PRs focused (~400–600 lines). CI AI review is advisory; only the Project Owner decides and merges.
- **Versioning:** Follow Semantic Versioning (`vMAJOR.MINOR.PATCH`).
- **Pre-PR Verification:** Always run `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo build --workspace --release` locally before opening a PR to conserve CI Free Tier quota. Do not invoke CodeRabbit in this repository; other verification plugins are only invoked after Owner ACC when relevant.
