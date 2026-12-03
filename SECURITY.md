# Security

## Reporting
**Do not** open a public issue for vulnerabilities. Report privately to maintainers (email/security advisory). Include reproduction + impact.

## Honest scope
- This project does not provide a security guarantee. `agentplex` `unverified` registry entries + `AGENTPLEX_ALLOW_UNVERIFIED` + installing external packages/skills/MCP can execute third-party code. **Only install sources you trust.**
- `agentplex` does not verify arbitrary commands; it avoids `shell=True`. 
- No `shell=True` for user-supplied sources (argv split). Still, review commands.
- `socialdl`/`yt-dlp`/`gallery-dl` + cookies; don't share cookies; downloads you own/are permitted.
- No secrets committed; `.gitignore` `.env`. Rotate keys if leaked.
- `SnipVault` `SNIPVAULT_KEY` encryption-at-rest; not a substitute for OS security.
- `MicroGate` TLS/mTLS you configure; not auto-TLS.
