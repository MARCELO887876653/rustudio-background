# Rustudio Web

Rustudio compiles to `wasm32-unknown-unknown` (WebGPU / WebGL2) and runs in desktop and mobile browsers, including iOS Safari and Android Chrome.

- **Hosted instance:** <https://web.rustudio.org>
- **Self-hosted release:** download `rustudio-web.tar.gz` from [GitHub Releases](https://github.com/rustudio-org/rustudio/releases)

## Quick Start (Self-Hosting from Release)

Requirements: **Node.js 20+**, **Python 3** (optional: `python3-pil` for smaller PBR material textures).

```bash
tar -xzf rustudio-web.tar.gz
cd rustudio-web
./start.sh
```

On first run, `./start.sh` downloads Roblox Studio's built-in content directly from Roblox's CDN (`setup.rbxcdn.com`) into `./studio-packs/` (no Roblox assets are committed to git or shipped in GitHub Releases) and starts `scripts/serve-web.mjs` on `http://127.0.0.1:8088`.

## Building from Source

Building Luau for `wasm32-unknown-unknown` requires [wasi-sdk](https://github.com/WebAssembly/wasi-sdk/releases) installed at `~/.local/wasi-sdk` (or `WASI_SDK_PATH`).

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk --locked   # or download trunk v0.22.2 binary

# Build Studio packs once (fetches from setup.rbxcdn.com if not installed locally)
python3 scripts/build-web-bundle.py --fetch

# Build release WASM + pre-compressed .br/.gz outputs
scripts/build-web-release.sh

# Serve locally on http://127.0.0.1:8088
node scripts/serve-web.mjs
```

## Sign-in Modes

The Account popover adapts automatically based on where Rustudio Web is hosted:

| Environment | Sign-in behavior |
| :--- | :--- |
| **Local / LAN / Tailscale** (`serve-web.mjs` on same network) | `.ROBLOSECURITY` cookie **and** Quick Sign-in (`Sign in with your browser`). |
| **Public hosted site** (e.g. `web.rustudio.org` with `/__rbx/` proxy) | `.ROBLOSECURITY` cookie sign-in (Roblox's Quick Sign-in enforces same-network IP matching and cannot be proxied remotely). |

## Production Architecture (`web.rustudio.org`)

- **Cloudflare Worker (`proxy/`):** Mounts `web.rustudio.org/__rbx/*`, `/__rbx_health`, and `/__diag` across Cloudflare's global edge with 24h edge caching for unauthenticated `*.rbxcdn.com` assets. Never logs or stores `.ROBLOSECURITY` cookies.
- **Origin VPS + Cloudflare Tunnel (`cloudflared`):** Serves `dist/`, `studio-packs/`, and the hardened Team Create WebSocket-to-UDP relay (`wss://web.rustudio.org/__tc_udp` -> Roblox `128.116.0.0/16` UDMUX only, with `Origin` allowlist + per-IP/global socket caps). Zero open inbound HTTP/HTTPS/UDP ports.
- **Updates:** `tools/web/deploy-vps.sh --release vX.Y.Z` verifies `SHA256SUMS`, atomically swaps `dist/` + `scripts/` while preserving `studio-packs/`, and restarts `rustudio-web.service`.
