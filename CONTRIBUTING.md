# Contributing

Thanks for your interest. This project aims to be **honest, safe, and correct**.

## Ground rules
- **Honesty**: no invented facts, package names, URLs, test results, or claims. Mark unknowns `unverified`.
- **No secrets**: never commit tokens, keys, `.env`, cookies, or personal data.
- **Respect law & platforms**: only what you own / have permission for; respect ToS, copyright, privacy.
- **No harm**: don't add malware, scraping-for-harm, DRM bypass, or guarantee-what-we-can't.
- Be kind. See `CODE_OF_CONDUCT.md`.

## Dev
```bash
# Python projects
python3 -m venv .venv && . .venv/bin/activate && pip install -e '.[dev]' && python -m pytest -q
# Go projects
go build ./... && go vet ./... && go test ./...
# Rust projects
cargo fmt --check && cargo test
```
CI runs the same. Keep tests green; add tests for changes.

## PRs
- Branch from `master`. Conventional commits. Update `CHANGELOG.md`. Update `README`/docs. No secrets.
- Verify external package/URL/provider names before marking `verified`.

## Reporting security
See `SECURITY.md`. **Do not** open public issues for vulnerabilities.
