# Agent playbook: public model index

This repository publishes a **public, agent-driven model index** so free-tier
LLM metadata (models, limits, capabilities, quality/speed hints) can be updated
by Codex, Claude, Cursor, or any research/coding agent without proprietary
Artificial Analysis / Index Intelligence credentials.

The dashboard and ranking enrichment read this index from disk. Values change
infrequently; prefer careful, cited updates over frequent noisy churn.

The bundled RemakeLive projection in `public-index/data/remakelive.json` is generated. Follow [the snapshot update procedure](../public-index/NOTICE.md) for upstream changes. Preserve exact route IDs, dated task scores and source attribution.

## Files

| Path | Role |
|---|---|
| `public-index/data/model-index.json` | Canonical public data (committed) |
| `public-index/schema/model-index.schema.json` | Strict JSON Schema (draft 2020-12) |
| `scripts/validate-model-index.ts` | Bun validator + optional normalizer |

## When to update

Update the index when you can verify a change from a primary source:

- A provider adds/removes a free-tier chat/media model
- Rate limits, context windows, or capability flags change
- You have a reproducible quality/speed observation worth recording
- Deployments move between platforms (e.g. new Groq/Cerebras/OpenRouter `:free` id)

Do **not** invent scores. If quality is unknown, omit the field or set it `null`.

## Research checklist

1. Identify the provider’s official model list / rate-limit docs.
2. Confirm the exact `modelId` string the FreeLLMAPI provider adapter uses
   (match `/v1` or provider console ids).
3. Record free-tier truth: free vs paid-only; do not mark paid models `freeTier: true`.
4. Capture limits (`rpm`/`rpd`/`tpm`/`tpd`) only when documented.
5. Capabilities: prefer explicit docs; unknown → omit or `false` only when the
   provider states lack of support.
6. Quality/performance: optional. Prefer comparable public evals or measured
   local samples. Document provenance in `sources[]`.
7. Set `lastVerified` to the UTC time you checked the primary source.

Useful starting points (non-exhaustive):

- Google AI Studio / Gemini API model docs
- Groq console model docs
- Cerebras / SambaNova / NVIDIA NIM model cards
- Mistral / Cohere / Z.ai docs
- OpenRouter free models (`:free` suffix)
- GitHub Models catalog
- Cloudflare Workers AI model list

## Edit procedure

1. Branch from `main` (or the active development branch).
2. Edit `public-index/data/model-index.json`.
3. Keep `version` as the **document format** semver (`1.0.0` unless the schema
   changes). Bump `generatedAt` and set `generator` to `agent`, `human`, or `mixed`.
4. Ensure every model has:
   - stable `id` (`^[a-z0-9][a-z0-9._/-]*$`)
   - ≥1 `deployments[]` entry with `platform`, `modelId`, `freeTier`, `capabilities.chat`
   - `lastVerified` ISO-8601 timestamp
5. Validate and normalize:

```bash
bun run validate:index
bun run scripts/validate-model-index.ts --write
```

6. Optionally exercise the server enrichment path:

```bash
cargo test -p server public_index --locked
# or start the server and POST /api/models/enrich-rankings
```

7. Open a PR with:
   - What changed (models/limits/capabilities/scores)
   - Primary source URLs
   - Validation command output
   - Any uncertainty explicitly called out

## Schema rules (summary)

- Root: `version`, `generatedAt`, `generator`, `models` (no extra keys)
- Platforms must be one of the enum in the schema (matches FreeLLMAPI `Platform`)
- Numbers are non-negative; unknown metrics use `null` or omit the field
- Prices are **USD per 1M tokens** under `pricing.*`
- Deployment uniqueness: each `(platform, modelId)` pair appears once in the file

## Matching behavior

The Rust `public-index` ranking source emits benchmarks keyed by deployment
`modelId` (and `platform/modelId`) so the existing enricher can match local
`models` rows. Metadata ingestion writes:

- `benchmark.public.intelligence` / `.coding` / `.agentic`
- `performance.output_tps` / `performance.ttft_ms`
- `context.total`, `price.*`, `capability.*`, `availability.free`

Manual overrides (`benchmark.manual.intelligence`) still win over the public index.

## Anti-patterns

- Re-adding Artificial Analysis API keys, env vars, or scrapers
- Copying proprietary benchmark tables without attribution/license clearance
- Marking gated models as free
- Interpolated or fabricated intelligence scores
- Huge unrelated refactors in the same PR as an index update

## Prompt template (paste into an agent)

```text
Update FreeLLMAPI's public model index.

1. Read docs/AGENT_INDEXING.md and public-index/schema/model-index.schema.json.
2. Research current free-tier models for: <providers>.
3. Patch public-index/data/model-index.json with verified changes only.
4. Run: bun run scripts/validate-model-index.ts --write
5. Summarize sources and open a PR.
```

## After merge

Deployments that ship the git tree automatically pick up the new file. Hosts
that copy only the binary should also copy `public-index/` (or set
`sources.public_model_index` in `config.toml` to an absolute path).
