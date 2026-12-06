# AGENTS.md

Rules for any AI agent (and human) committing to this repo. `CLAUDE.md` imports this file.

## 1. Git: one commit per push
- Before `git push`, check what is unpushed: `git log @{u}..HEAD --oneline`.
- More than one unpushed commit → squash into one:
  - Branch tracks a remote: `git reset --soft @{u} && git commit`
  - New branch, no upstream: `git reset --soft $(git merge-base HEAD origin/HEAD) && git commit`
  - Nothing pushed ever (no remote yet): squash to a single root commit.
- The squashed message summarizes all changes (imperative subject ≤72 chars, body = why).
- Never amend, rebase, squash, or force-push commits that already exist on origin.

## 2. This repo is public
### Never commit secrets or PII
- Review `git diff --cached` before every commit. Run `gitleaks protect --staged` if installed.
- Blocked: API keys, tokens, passwords, private keys/certs, connection strings with credentials, `.env` files, cloud/account IDs tied to billing, internal hostnames/IPs, real names, emails, phone numbers, addresses, customer or user data, logs/dumps containing any of these.
- Config comes from env vars or a secret manager. Commit `.env.example` with placeholders only.
- Test fixtures use obviously fake data (`user@example.com`, `555-0100`).
- If a secret was committed: stop, tell the maintainer, treat it as leaked (rotate it). Deleting it in a later commit does not remove it from history.

### Never commit a security vulnerability
- Validate and encode at every trust boundary (input, output, file paths, URLs).
- Parameterized queries only; no string-built SQL/shell commands; no `eval` on untrusted data.
- Never disable TLS verification, auth checks, CSRF, CORS limits, or CSP to "make it work".
- Least privilege for tokens, IAM roles, file permissions, containers. Deny by default.
- Don't log secrets, tokens, or PII.
- Dependencies: well-maintained, pinned via lockfile, no unknown or typo-squatted packages. Don't add one for a few lines of code.
- Crypto: use standard libraries and current algorithms; never roll your own.

### Never commit anything legally risky
- Only code, data, fonts, images, and models we have rights to. Respect licenses: keep notices, check compatibility with this repo's license.
- No code copied from proprietary, leaked, or unknown-license sources.
- No tooling for unauthorized access, ToS-violating scraping, or circumventing DRM/paywalls.
- Unsure? Stop and ask before committing.

## 3. Code quality (Code Complete / Clean Code)
- Goal: manage complexity. Readable beats clever.
- Names reveal intent. No unclear abbreviations. One name per concept.
- Functions are small, do one thing, at one level of abstraction. ≤3 parameters typical; no boolean flag parameters.
- Remove duplication, but don't abstract before the third occurrence.
- Keep scope small: declare variables near use, prefer immutable values, avoid globals.
- Errors: handle explicitly, fail fast, add context. Never swallow exceptions. Assertions for internal invariants; validation at boundaries.
- Fewer comments, more descriptive names. If code needs a comment to explain *how* it works, rename or restructure it instead.
- The only inline comment allowed is a concise *why*: the reason behind a non-obvious decision (a workaround, a constraint, a rejected alternative). Exception: doc comments on files, classes, and functions (Javadoc, rustdoc `///`, JSDoc, docstrings).
- Delete dead and commented-out code.
- Requirements → tests: every requirement (see `PLAN.md` / issue) has at least one test that names it, e.g. `test_req_03_rejects_expired_token`. New behavior ships with tests; a bug fix starts with a failing regression test. Tests are fast, deterministic, readable.
- Follow the repo's formatter, linter, and existing conventions. Leave touched code cleaner, but no drive-by refactors outside the task.

## 4. Architecture (SOLID, where it applies)
- **S**ingle responsibility: a module has one reason to change.
- **O**pen/closed: extend via new code (composition, strategies) rather than editing stable code.
- **L**iskov: subtypes honor the base contract; no surprising overrides.
- **I**nterface segregation: small, client-specific interfaces.
- **D**ependency inversion: core logic depends on abstractions; I/O, frameworks, and vendors sit at the edges.
- Don't add interfaces or layers without a second implementation or a real test seam. Indirection has a cost.

## 5. System quality (Designing Data-Intensive Applications)
- Reliability: expect faults. Timeouts on every network call; retries with backoff + jitter; idempotent writes (idempotency keys) for anything retried; degrade gracefully.
- Scalability: know the load parameters. Measure p95/p99, not averages. No unbounded queries, queues, or results: paginate and limit.
- Maintainability: structured logs, metrics, health checks; simple designs; easy to change.
- Data: one source of truth; derived data (caches, indexes, views) must be rebuildable. Choose storage by access pattern.
- Schema/API evolution: backward + forward compatible. Expand → migrate → contract. Version message and API formats.
- Consistency: state the guarantee you rely on (transaction, isolation level). Guard against lost updates and write skew (constraints, optimistic locking).
- Distributed: assume partitions and clock skew; never order cross-machine events by wall clock. At-least-once delivery → idempotent consumers. Use an outbox instead of dual writes.
- Batch/stream jobs: deterministic and re-runnable.
- Scale the rigor to the system: a script doesn't need sharding.

## 6. Working style
- Small, focused changes. Run tests and linters before committing.
- Hand-off docs: multi-step work is tracked in `PLAN.md` (goal, numbered requirements, decisions) and/or `TASKS.md` (`- [ ]` checklist). Tick items as they finish so the next agent session can pick up cold. No secrets or PII in them.
- Destructive operations (dropping data, deleting files, force operations) need explicit maintainer approval.
- Report back short: what changed, how it was verified, what's next.
