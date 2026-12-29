# FreeLLMAPI V2

FreeLLMAPI is a Rust backend with an OpenAI-compatible API and a Vue 3 / Vize / WindRust administration client. It aggregates free-tier models from Google, Groq, Cerebras, SambaNova, NVIDIA, Mistral, OpenRouter, GitHub Models, Cohere, Cloudflare, Z.ai, and custom OpenAI-compatible providers.

## Architecture

- `crates/freellmapi` — public Rust embedding facade for the proxy lifecycle and model discovery.
- `crates/server` — Rust HTTP server implementation, provider adapters, routing, SQLite persistence, health checks, analytics, and graceful shutdown.
- `crates/getmodelsapi` — Rust model discovery, scraping, filtering, enrichment, caching, and serialization.
- `crates/tray` — lightweight native desktop tray launcher, kept separate so tray builds do not compile the server dependency tree.
- `crates/env` — small shared runtime path-discovery crate used by the server and tray launcher.
- `client` — Vue 3 / Vize / WindRust / TypeScript dashboard (Bun).
- `shared` — TypeScript types shared with the dashboard.

The backend and model-discovery implementations are entirely Rust. The frontend remains TypeScript (Vue SFCs) as intended.

## Use as a Rust library

The public embedding crate is `freellmapi`. It exposes the server lifecycle
(`ServerBuilder`/`ServerHandle`), the complete `Config` structure, and the
model-discovery API under `freellmapi::models`. Pin an immutable commit or tag
when consuming it from git:

```toml
[dependencies]
freellmapi = { git = "https://github.com/nglmercer/freellmapiV2", rev = "<commit-or-tag>" }
tokio = { version = "1", features = ["full"] }
```

```rust
use freellmapi::{Config, ServerBuilder};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut config = Config::default();
    config.server.port = 0; // choose a free local port
    config.database.path = Some("data/embedded.db".into());

    let server = ServerBuilder::new(config)
        .with_logging(false)          // the host application owns tracing
        .with_process_signals(false)  // the host application owns signals
        .with_background_tasks(true)
        .start()
        .await?;

    println!("OpenAI base URL: {}", server.openai_base_url());
    server.shutdown().await?;
    Ok(())
}
```

`server.shutdown()` saves runtime state and waits for graceful shutdown. To
reuse the normal `config.toml` loading behavior instead of constructing
`Config` manually, start with `ServerBuilder::from_config_file()`. If only
model discovery is needed, depend on the smaller `getmodelsapi` crate instead
and call `getmodelsapi::get_models`.

The server currently keeps SQLite, authentication, provider routing, and
runtime state process-wide, so one process should initialize one server
configuration at a time. Install the configuration through `ServerBuilder`
before calling APIs that read global server state. Sequential restart after a
clean shutdown is supported, but independent isolated servers in one process
are not yet supported.

The supported consumption mode is a pinned git revision; crates.io publication
is not available yet. A future Node/N-API package should wrap this lifecycle
API while keeping HTTP `/v1` as the language-neutral application interface.

## Requirements

- Rust stable
- Bun 1.4+
- (Node is optional; Bun runs client scripts)
- SQLite support provided by the Rust dependencies

## Development

```bash
git clone https://github.com/nglmercer/freellmapiV2
cd freellmapiV2

bun install
bun run build:client

cargo run -p server
```

The API listens on `127.0.0.1:3001` by default. The dashboard development server can be started with `bun run dev:client`.

## Rust checks

```bash
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Network-dependent provider smoke tests are intentionally excluded from normal tests. Run them explicitly with `GETMODELS_NETWORK_TESTS=1` when validating provider availability.

## Release build

```bash
bun run build:client
cargo build --release -p server
./target/release/server
```

## Portable releases

Tag pushes matching `v*` run the release workflow, build the dashboard and
server on Linux and Windows, smoke-test each packaged server, and publish the
archives to a GitHub Release:

```bash
git tag v0.1.0-rc.1
git push origin v0.1.0-rc.1
```

The Linux archive is `freellmapi-linux-x86_64.tar.gz`; the Windows archive is
`freellmapi-windows-x86_64.zip`. Each archive contains the `freellmapi` server,
`freellmapi-cli`, the optional tray launcher, the built dashboard, example
configuration, license, and a SHA-256 checksum file. Run the server from the
unpacked directory and open `http://127.0.0.1:3001`; its database and runtime
state are stored beside the executable unless `FREELLMAPI_CONFIG` or a config
file overrides that location.

## Docker image

The experimental Dockerfile packages a released Linux x86_64 artifact, verifies
its SHA-256 checksum, and runs the server as a non-root user. It uses the
published release selected by `VERSION` (default `v0.1.0-rc.2`):

```bash
docker build -t freellmapi:local --build-arg VERSION=v0.1.0-rc.2 .
docker network create freellmapi 2>/dev/null || true
docker run -d --name freellmapi --network freellmapi \
  -p 127.0.0.1:3001:3001 \
  -v freellmapi-data:/app/data \
  freellmapi:local
```

The container workflow publishes release images as
`ghcr.io/nglmercer/freellmapi:<tag>`; prerelease tags do not move `latest`.

Open `http://127.0.0.1:3001` for the dashboard. The named volume preserves the
SQLite database, provider keys, accounts, and runtime state. Bind the host side
to `0.0.0.0` only when the deployment intentionally exposes the service.

**Important bootstrap window:** until the owner exists, `POST /api/account/create`
is intentionally unauthenticated. Provision the owner immediately after first
start, before attaching other containers to the `freellmapi` network or exposing
the host port publicly. A container on the same Docker network could otherwise
claim the installation during that first-boot window. The dedicated network in
the example above is safe when no other containers are attached to it during
bootstrap.

Headless provisioning is possible without browser automation: create the owner
once, keep the session cookie, enable an anonymous provider, then create a
unified API key:

```bash
base=http://127.0.0.1:3001
curl -c cookies.txt -X POST "$base/api/account/create" \
  -H 'content-type: application/json' \
  -d '{"username":"admin","password":"change-me"}'
curl -b cookies.txt -X POST "$base/api/keys" \
  -H 'content-type: application/json' \
  -d '{"platform":"kilo","key":"anonymous"}'
curl -b cookies.txt -X POST "$base/api/auth/api-key/create" \
  -H 'content-type: application/json' \
  -d '{"name":"automation"}'
```

The last response contains the API key in its top-level `key` field. Use it as
`Authorization: Bearer <key>` for `/v1/*` requests. Then confirm that a second
owner cannot be created; this should print HTTP `403`:

```bash
curl -sS -o /dev/null -w '%{http_code}\n' -X POST "$base/api/account/create" \
  -H 'content-type: application/json' \
  -d '{"username":"other","password":"not-allowed"}'
```

## Dashboard acceptance tests

Run these after installing Bun, Node 24, Rust and the project dependencies.

```bash
bun run demo:install
bun run test:dashboard
```

Each suite starts the Rust dashboard on loopback with its own temporary SQLite
database. Background sync is off. Playwright exercises account sessions, setup,
provider and model administration, routing, media declarations and analytics.
Upstream chat, media generation, credential checks and external sync use fixtures.
No provider key is required.

To rerun an individual suite after a build, use `node demo/parity.mjs play`.
The `baseline` suite replays eight workflows shared with the React dashboard.
Set `DASHBOARD_DIST` to a reference build to compare those actions. Set
`DASHBOARD_EVIDENCE` to an output directory for desktop and mobile screenshots
from the `smoke` suite. Set `CHROMIUM_PATH` to use a system Chromium executable.

## Playwright onboarding demo

The Playwright demo is both a short guided onboarding recording and a
superficial end-to-end pipeline verification. It starts the compiled server
with an isolated database, waits for initial model synchronization, creates
the owner account, enables anonymous Kilo access, creates a unified API key,
opens the playground, verifies authenticated `/v1/models`, and captures
screenshots plus video.

```bash
bun install
bun run demo:install
bun run demo
```

Artifacts are written to `demo-artifacts/latest` (ignored by git). Set
`DEMO_LIVE_CHAT=1` to add a real upstream chat probe through the playground;
that optional probe depends on external provider availability. CI runs the
non-live version and uploads the artifacts for inspection.

### Desktop tray launcher

The optional desktop build is a native tray-only launcher. It starts the
server on `127.0.0.1`, opens the dashboard in the user's existing browser, and
does not embed a webview or require Tauri. No manually created `.env` file is
needed: the launcher keeps generated runtime state in the platform's local
application-data directory.

```bash
bun run build:desktop
./target/release/freellmapi-tray
```

The tray menu provides dashboard, setup, restart, and quit actions. On first
launch the browser is taken through the normal account setup. The launcher
generates a random shutdown token for each run and passes it to the server
through its environment, so graceful shutdown works without any credential on
disk.

For distribution, place these files in one application directory:

```text
freellmapi-tray(.exe)
server(.exe)
resources/client/dist/index.html and the built assets
```

The launcher also accepts `FREELLMAPI_SERVER_BIN`, `FREELLMAPI_STATIC_DIR`, and
`FREELLMAPI_DATA_DIR` when a different layout or data location is required.

### Linux desktop tray

The tray launcher requires a graphical Linux session and GTK 3/AppIndicator
runtime support. Installing the libraries alone is not sufficient when no
graphical session is available.

Build dependencies on Debian/Ubuntu:

```bash
sudo apt install libgtk-3-dev libappindicator3-dev libxdo-dev
```

The launcher runs its GTK tray event loop separately from the server and opens
the dashboard in the user's normal system browser. For SSH, headless, or
server deployments, use the `server` binary instead:

```bash
cargo run -p server
```

## Configuration

No configuration file is required. Every setting is optional and has a default,
so a release build runs as is.

Non-secret settings live in `config.toml` in the project root, or in the file
named by `FREELLMAPI_CONFIG`. Copy [`config.example.toml`](config.example.toml)
as a starting point. Sections:

- `[server]`: `port` (default `3001`), `bind_address` (default `127.0.0.1`; set `0.0.0.0` only when the deployment intentionally exposes the service), `static_dir`.
- `[database]`: `path` (default `data/freeapi.db`, or the legacy `server/data/freeapi.db` when that file already exists).
- `[logging]`: `enabled`, `level` (a `tracing` filter such as `info,tower_http=debug`).
- `[dashboard]`: `origins`, an allowlist for cross-origin dashboard requests.
- `[limits]`: `v1_max_body_bytes` and `v1_media_max_body_bytes`.
- `[media]`: `max_concurrency`.
- `[sources]`: `huggingface_metadata_repos`, `public_model_index`.

Unknown keys are rejected, so a typo stops startup with a message that names the
field. The file never holds secrets.

Secrets are never read from `config.toml`. They are managed in the dashboard or
stored encrypted in the database:

- Provider API keys are added in
  **Configure providers**.
- The provider-key encryption key and the session/auth signing secret are generated
  on first start and stored in the database.

Two environment variables remain for secrets and launcher plumbing:
`BETTER_AUTH_SECRET` (optional signing secret, at least 32 characters) and
`FREELLMAPI_SHUTDOWN_TOKEN` (set by the desktop launcher). The Vite dev server
still reads `PORT` for its proxy target.

### Accounts and API keys

Authentication uses [Better Auth for Rust](https://github.com/nglmercer/better-auth-rs).

- **Dashboard:** the first visit asks for a username and password and creates
  the single owner account. Once it exists, the dashboard asks for the same
  username and password. The session is an `HttpOnly` cookie; sign out from the
  header.
- **Join code:** on the Keys page, generate a fast-join code. Enter it on the
  sign-in screen's "Join code" tab, or open the join link
  (`/?join=CODE`), to sign in on another device without the password. Generating
  a new code invalidates the old one; revoke removes it. The code is shown only
  once and stored only as a hash. Treat it like the password.
- **OpenAI-compatible API (`/v1/*`):** create API keys on the Keys page. Send one
  as `Authorization: Bearer <key>` or `x-api-key: <key>`. Keys can be revoked
  there. A dashboard session also works, which is how the playground calls `/v1`.
- Browser-based local development with Vite (`bun run dev:client`) works with no
  extra configuration.

### Database compatibility

Existing provider keys and models are preserved. When `database.path` is not set in `config.toml`, the server first uses an existing legacy database at `server/data/freeapi.db`; if it does not exist, it creates the new default at `data/freeapi.db`. Runtime state is stored as `runtime-state.json` beside the selected database. The migration creates missing tables and columns in place and is idempotent; it does not reset or recreate an existing database.

The authentication change is not backward compatible. The old `ADMIN_API_KEY` and the unified proxy key are no longer read. After upgrading, open the dashboard, create the owner account, and create new API keys for your clients.

## API

Public routes: `/api/ping`, `/api/account-status` (reports whether the owner
account exists), `/api/account/create` (creates the owner from a username and
password, once), `/api/account/join` (signs in with a join code), and the Better
Auth routes under `/api/auth/*` (username sign-in at `/api/auth/sign-in/username`,
sign-out, session lookup, and API-key management at `/api/auth/api-key/*`).

The join code is managed at `/api/account/join-code` (`GET` status, `POST` to
generate, `DELETE` to revoke) and requires a dashboard session.

Dashboard routes (`/api/keys`, `/api/models`, `/api/fallback`, `/api/analytics`,
`/api/health`, `/api/settings`, `/api/providers`, and the rest of `/api/*`)
require a signed-in session cookie. `/api/shutdown` accepts that session or the
launcher's per-run token; it requests a graceful stop.

OpenAI-compatible routes (`/v1/models`, `/v1/chat/completions`, and
`/v1/completions`) require an API key or a dashboard session.

Multimodal routes (`/v1/audio/*`, `/v1/images/*`, `/v1/embeddings`, `/v1/videos`)
also require an API key or a dashboard session. They serve only models declared
through `/api/media-models`. See [docs/multimodal.md](docs/multimodal.md) for the
endpoints, capabilities, fallback rules, and limitations.

Ranking enrichment loads `public-index/data/model-index.json` by default and reuses a successful source snapshot for 24 hours during scheduled model syncs. The administrative ranking-sync endpoint forces a fresh read.

The server supports streaming and non-streaming responses, tool calls, multimodal messages, parallel non-streaming choices, fallback routing, sticky sessions, rate limiting, and request analytics.

### Test an exact provider/model pair

In **Playground**, select a provider and model and send a short message. Leave
the provider at **Auto** for normal fallback routing. Clients can do the same
by including the FreeLLMAPI-specific `provider` field in
`POST /v1/chat/completions`:

```json
{
  "provider": "openrouter",
  "model": "vendor/model-id:free",
  "messages": [{"role": "user", "content": "Reply with pong."}],
  "max_tokens": 32
}
```

Use the exact `owned_by` and `id` values returned by authenticated
`GET /v1/models`. A server with this feature advertises
`"provider_selection": true` on that response. A pinned request never falls
back to another deployment and still obeys configured routing policy and model
availability. `x-routed-via` identifies the selected route when it is contacted.
An upstream HTTP 429 remains 429; other provider HTTP errors keep the original
code in `error.upstream_status`, with a typed category for configuration,
credentials, credits, endpoint, or request incompatibility as applicable.

## Command-line client

`freellmapi-cli` talks to a running server from the terminal. Build it with the
server (`cargo build --release -p server --bin freellmapi-cli`).

```sh
export FREELLMAPI_URL=http://127.0.0.1:3001
export FREELLMAPI_API_KEY=...            # or: FREELLMAPI_USER=... FREELLMAPI_PASSWORD=...

freellmapi-cli models --capability speech
freellmapi-cli chat "hola"                        # one question
freellmapi-cli chat "¿qué ves?" -i foto.png       # attach an image
freellmapi-cli chat "transcribe" -a nota.wav -d notas.txt
freellmapi-cli chat                               # interactive: /image, /audio, /doc, /model, /clear, /exit
freellmapi-cli speak "hola" -o voz.mp3 -m <tts-model>
freellmapi-cli transcribe nota.wav -m <stt-model>
freellmapi-cli image "un gato" -o gato.png -m <image-model>
freellmapi-cli embed "uno" "dos" -m <embedding-model>
```

The password is read only from `FREELLMAPI_PASSWORD`, never a flag, and nothing
is written to disk. Documents must be UTF-8 text; PDF and Word are not supported.

## Maintenance commands

To probe every currently enabled model/key pair using the configured providers:

```bash
cargo run -p server --bin test_all_models
```

To run the network provider tests locally:

```bash
GETMODELS_NETWORK_TESTS=1 cargo test -p getmodelsapi --test getmodels -- --nocapture
```

## License

[MIT](./LICENSE)

## Model intelligence

The Models dashboard covers explorer, sources, match review, and routing simulation.

**Models → Metrics and local performance** shows the bundled
[RemakeLive Model Index](https://remakelive.github.io/model-index/) for exact
provider and model IDs. View catalog limits and prices, expand dated LiveBench
tasks, compare runs or follow **Contribute evidence** to draft a public correction.
Short external probes remain separate from local speed. Unknowns stay blank.
See [coverage, attribution and update instructions](public-index/NOTICE.md).

The local [ranking index](docs/AGENT_INDEXING.md) remains editable. Models.dev,
OpenRouter and LiteLLM are enabled by default for metadata refresh. Hugging Face
is optional. See [model intelligence](docs/model-intelligence.md) for the evidence contract.

