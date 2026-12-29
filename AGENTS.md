# Agent notes for FreeLLMAPI

## Public model index

Free-tier model quality, limits, and capability metadata are maintained as a
**public, versioned JSON index** in this repository:

- Data: [`public-index/data/model-index.json`](public-index/data/model-index.json)
- Schema: [`public-index/schema/model-index.schema.json`](public-index/schema/model-index.schema.json)
- Validate: `bun run validate:index`

Coding and research agents (Codex, Claude, Cursor, etc.) should follow the
playbook in [`docs/AGENT_INDEXING.md`](docs/AGENT_INDEXING.md) when updating the
index. Do **not** reintroduce Artificial Analysis / Index Intelligence API keys
or scrapers.

The bundled RemakeLive projection in `public-index/data/remakelive.json` is generated. Follow [the snapshot update procedure](public-index/NOTICE.md) for upstream changes. Preserve exact route IDs, dated task scores and source attribution.

## Frontend toolchain

The dashboard is Vue 3 + Vize + WindRust + Bun under `client/`. Prefer literal
`class="…"` utility strings so the WindRust WASM plugin can extract them.

## Backend

Rust workspace under `crates/`. Keep OpenAI-compatible `/v1` behavior stable.
The server loads the public index for ranking enrichment (`public-index` source).
