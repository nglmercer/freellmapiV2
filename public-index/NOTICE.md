# RemakeLive Model Index in FreeLLMAPI

FreeLLMAPI embeds a projection of [Model Index at 569b7de](https://github.com/RemakeLive/model-index/tree/569b7dedf9058b9ba7291e9ade54318f7e15ca66/public/api/v1).
The projection is read-only. Startup and routing require no Model Index service,
keys or network. Links to the [live catalog](https://remakelive.github.io/model-index/)
open only on request and may show newer data.

## Coverage and interpretation

- The 2026-12-29 snapshot maps 1,031 IDs across 12 provider namespaces. Of these,
  28 are FreeLLMAPI identifiers only and 37 are archived. No providers,
  credentials, free tiers or enabled models are added. Provider and model ID
  must match exactly, including case, slashes, versions and suffixes. The only
  translated provider name is cloudflare-workers-ai → cloudflare.
- Models → Metrics and local performance and the 2–4 model comparison read
  the optional `modelIndex` field of authenticated metadata and comparison
  responses. The public index switch in Sources controls the projection.
  Configuring a different `sources.public_model_index` path also bypasses it.
  Existing local ranking data remains independently editable in `data/model-index.json`.
- Routing uses only non-archived deployment token limits as safety caps when
  a fresh deployment metric is absent. A catalog context can tighten a known
  context. Unknown context remains subject to existing policy. The simulator
  reports the available caps and deployment hash in `metrics.modelIndexCaps`.
  Account pricing, required capabilities and free-only eligibility keep their
  existing sources. Catalog pricing is USD per million input or output tokens.
- 320 deployment IDs link to 105 model references with 163 LiveBench runs.
  Compare the same dated task and inspect run settings. Multiple runs stay
  separate. No cross-task average or synthetic intelligence rank is computed.
  The 801 short probes on 10 OpenRouter routes measure median TTFT and reported
  output rate for 2–20 tokens including router overhead. These values never
  feed local telemetry, rankings or other routes, including `:free` variants.

## Attribution and changes

Keep this notice and [the models.dev MIT notice](LICENSE.models.dev) with
redistributions. The data has separate terms from FreeLLMAPI's code.

- © 2026 [Model Index contributors](https://github.com/RemakeLive/model-index/blob/569b7dedf9058b9ba7291e9ade54318f7e15ca66/NOTICE),
  [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) for original
  observations and annotations. We selected supported providers, omitted
  unused fields and grouped records by deployment and reviewed reference.
- © 2025 [models.dev](https://models.dev/api.json), MIT. Deployment catalog,
  IDs and selected attributes. FreeLLMAPI seed IDs retain the [project license](../LICENSE).
- [LiveBench](https://livebench.ai/), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
  Model Index extracted and relabeled task columns, linked model IDs and
  excluded missing or malformed cells. We retained linked scores, dates,
  settings and original CSV links per run. No benchmark questions are included.
- [Jonathan Wrede, llm-bench-data](https://github.com/Jwrede/llm-bench-data/tree/a8f21b9b7ed4596e270c86aec83f87406e79ef85/data/2026-12),
  [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Model Index
  filtered invalid, very short and long probes, then computed separate medians.
  We retained eligible route medians, sample counts and dates. No endorsement is implied.

## Updating the snapshot

1. Review the upstream commit, source dates, rights, mapping changes and
   upstream validator/test results. Inspect source and manifest differences.
   Pin the full commit and independently checked manifest SHA-256 in
   `scripts/model-index.ts`. Do not pin a moving branch.
2. Run `bun run update:index` or pass the checked-out `public/api/v1` directory
   as its argument. The generator checks file sizes, digests, version, revision,
   source dates relative to the snapshot, conflicts and route identity. Review
   the generated diff before accepting the printed projection SHA-256. A changed
   projection fails validation until you update the digest and coverage tests.
3. Update this notice and tests. Run `bun run validate:index` offline,
   `bun run check:index` against the pinned release, `cargo test --workspace --locked`
   and `bun run test:dashboard`. Submit the reviewed changes together.
   Revert the projection and pin together to roll back.
