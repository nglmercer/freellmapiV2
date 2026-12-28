# Migration plan: `nglmercer/freellmapiV2` → RemakeLive

This document is a practical checklist for moving FreeLLMAPI V2 into the
[RemakeLive](https://github.com/RemakeLive) GitHub organization while preserving
history, redirects, CI/CD, deployment, and consumer links.

## Goals

- Own the project under `RemakeLive` with clear branding and permissions.
- Keep GitHub redirects for clones, issues, and PRs where possible.
- Update package/metadata URLs, CORS, and deploy configuration without downtime.
- Align the frontend toolchain (Vue + Vize + WindRust + Bun) with other RemakeLive apps.

## Option A — Transfer the existing repository (preferred)

**When to choose:** You want to keep stars, issues, PR history, release assets, and automatic redirects.

1. Confirm you are an owner of `nglmercer/freellmapiV2` and an owner/admin of `RemakeLive`.
2. GitHub → repo **Settings → General → Danger Zone → Transfer ownership** → `RemakeLive`.
3. Choose the new name (recommendation below) and transfer.
4. GitHub keeps redirects from `nglmercer/freellmapiV2` → the new location for clones, issues, and PRs.
5. Update local remotes: `git remote set-url origin git@github.com:RemakeLive/<new-name>.git`.

**Pros:** History intact, redirects for a long period, least consumer breakage.  
**Cons:** Requires org admin rights; some integrations (webhooks, GitHub Apps) need re-authorization.

## Option B — New repository + archive the old one

**When to choose:** You need a clean slate, different default permissions, or cannot transfer.

1. Create `RemakeLive/<new-name>` (empty, no README).
2. Push all branches and tags:  
   `git push --all git@github.com:RemakeLive/<new-name>.git`  
   `git push --tags git@github.com:RemakeLive/<new-name>.git`
3. Mirror release assets or cut a new release from the same commit.
4. Mark `nglmercer/freellmapiV2` as archived with a banner linking to the new repo.
5. There are **no** automatic GitHub redirects; update every URL manually.

## Recommended naming

| Candidate | Notes |
|---|---|
| `freellmapi` | Clean product name; preferred if available |
| `freellmapi-v2` | Keeps the V2 signal if `freellmapi` is reserved |
| `FreeLLMAPI` | Avoid mixed case on GitHub; use lowercase repo names |

Docs, crates, and npm workspace names can keep the `freellmapi` product string even if the GitHub repo slug differs.

## Post-transfer / post-create checklist

### 1. Repository settings

- [ ] Visibility (public recommended for the agent-driven public index).
- [ ] Default branch (`main`).
- [ ] Branch protection on `main` (required checks, linear history optional).
- [ ] Delete branch on merge.
- [ ] Pages (if docs site remains under `docs/`).
- [ ] Topics: `llm`, `openai-compatible`, `rust`, `vue`, `vize`, `windrust`, `bun`.
- [ ] CODEOWNERS under RemakeLive teams.

### 2. Permissions and teams

- [ ] Grant RemakeLive maintainers write/admin.
- [ ] Move personal deploy keys to org secrets / GitHub Environments.
- [ ] Re-install required GitHub Apps (Cursor, release bots, container registry) on the org repo.
- [ ] Confirm Packages/GHCR package ownership if container images move with the repo.

### 3. CI/CD and secrets

Audit `.github/workflows/` (`ci.yml`, `release.yml`, `container.yml`, `provider-smoke.yml`):

- [ ] Re-create repository secrets under RemakeLive (or org-level secrets):
  - Provider smoke keys (if any)
  - Container registry tokens
  - Signing / release tokens
  - Any deploy credentials previously on the personal repo
- [ ] Update `permissions:` blocks if org default GITHUB_TOKEN policies differ.
- [ ] Confirm `bun install` / `bun run build:client` and `cargo` caches still hit.
- [ ] Re-run a dry release on a tag from the new repo before cutting a public release.

### 4. Deployment, hosting, and domains

- [ ] Point deploy scripts and hosts at the new clone URL.
- [ ] Rebuild container image from RemakeLive package/release URL (Dockerfile currently pulls a GitHub release tarball — update owner/name).
- [ ] DNS / reverse proxy unchanged unless the public hostname changes.
- [ ] If a marketing domain serves the dashboard, keep SPA `base` and CORS origins in sync.

### 5. CORS, config, and environment variables

- [ ] `config.toml` `[dashboard].origins` — add production dashboard origins.
- [ ] Remove obsolete `ARTIFICIAL_ANALYSIS_API_KEY` from host env (no longer used).
- [ ] Confirm `sources.public_model_index` path still resolves next to the binary / project root.
- [ ] Tray / desktop builds that embed repo URLs for updates.

### 6. Code and documentation references

Search and update:

- [ ] `Cargo.toml` workspace `repository` URL
- [ ] `README.md` clone URLs and badges
- [ ] `docs/**` links
- [ ] `package.json` / `client/package.json` repository fields if present
- [ ] `public-index/schema` `$id` URI
- [ ] Embedding examples that pin `git = "https://github.com/nglmercer/freellmapiV2"`
- [ ] Demo / Playwright docs

### 7. Consumer communication

- [ ] Release note: “Repository moved to RemakeLive”.
- [ ] Pin an issue on the old repo (Option B) or rely on GitHub’s transfer banner (Option A).
- [ ] Notify downstream crates that depend via git URL to retarget `rev`/`tag`.

## Frontend toolchain alignment (already in this refactor)

After migration, RemakeLive apps share:

- Vue 3 + `@vizejs/vite-plugin` (Vize)
- `@windrust/wasm` / WindRust utility CSS
- Bun for install/scripts

No extra org migration step is required beyond ensuring CI runners have Bun and Rust.

## Public model index after migration

The agent-driven index under `public-index/` is part of the git tree. After the move:

- Agents open PRs against `RemakeLive/<repo>`.
- Raw GitHub / jsDelivr URLs in `docs/AGENT_INDEXING.md` must use the new owner/name.
- Keep the schema `$id` and validation script paths stable (`bun run validate:index`).

## Step-by-step (Option A, condensed)

1. Freeze merges on `nglmercer/freellmapiV2` for the transfer window.
2. Ensure `main` is green (CI + `bun run build:client` + `cargo test --workspace` + `bun run validate:index`).
3. Transfer ownership to `RemakeLive` with the chosen name.
4. Re-authorize GitHub Apps and recreate secrets.
5. Update URL references in a follow-up PR on the new repo.
6. Rebuild and publish a release from RemakeLive.
7. Smoke-test Docker image, desktop tray, and dashboard against production origins.
8. Announce the move.

## Rollback

- **Option A:** GitHub support can help reverse a transfer in limited cases; prefer fixing forward. Keep a local mirror (`git clone --mirror`) before transferring.
- **Option B:** Un-archive the old repo and point consumers back; delete or archive the RemakeLive copy if abandoned.

## Mirror backup (do this before either option)

```bash
git clone --mirror https://github.com/nglmercer/freellmapiV2.git freellmapiV2.git
# store freellmapiV2.git somewhere durable until the move is verified
```
