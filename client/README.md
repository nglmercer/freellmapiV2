# FreeLLMAPI client

Vue 3 dashboard compiled with **Vize** (`@vizejs/vite-plugin`), styled with **WindRust** (`@windrust/wasm`), and managed with **Bun**.

```bash
bun install
bun run dev      # Vite + proxy to the Rust server
bun run build    # emits client/dist for the server SPA fallback
bun run check    # tsc + vize check
```

The Rust server serves `client/dist` in production. Artificial Analysis UI was removed; model quality comes from `public-index/`.
