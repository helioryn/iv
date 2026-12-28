# IV desktop packaging and signing prep (P3-S6)

Local build, signing, and release-prep notes for the Tauri 2 desktop client
(`iv-cockpit-desktop`). This document is **prep only**. Nothing here publishes a
release, uploads an artifact, or embeds signing secrets.

**Risk tier:** amber (packaging/signing). Public release remains owner-gated.

**Auto-updater:** deferred. `bundle.createUpdaterArtifacts` is `false`, the
updater plugin is not wired, and the desktop host refuses to start if updater
enablement is requested.

**Network boundary:** the managed `iv-cockpitd` child binds `127.0.0.1` only,
with a per-launch token and the daemon origin check. The desktop host never
opens a remote listener.

## What gets packaged

| Piece | Role |
| --- | --- |
| `iv-cockpit-desktop` | Tauri 2 host window (`IV / The Drip`) |
| `iv-cockpitd` | Loopback daemon + static UI server, started as a child process |
| `cockpit/ui/dist` | Local React/Vite bundle; no CDN, fonts, or remote assets |

The host picks a free `127.0.0.1` port, starts `iv-cockpitd --bind 127.0.0.1`,
injects the per-launch token into the webview, and sends `SIGTERM` (or the
platform equivalent) when the window/app exits.

## Common local prep (all platforms)

From the repository root:

```sh
# 1. UI bundle (local assets only)
cd cockpit/ui
npm ci
npm run typecheck
npm run test
npm run build

# 2. Daemon binary
cd ..
cargo build -p iv-cockpitd --release --locked

# 3. Desktop host (requires platform webview/SDK)
cargo build -p iv-cockpit-desktop --release --locked
```

Optional Tauri CLI (not required to compile the crate):

```sh
cargo install tauri-cli --version "^2.0.0" --locked
cd cockpit/crates/iv-cockpit-desktop
cargo tauri build
```

Place a copy of `iv-cockpitd` next to `iv-cockpit-desktop` (or set
`IV_COCKPITD`) so the host can spawn it. Point `IV_UI_DIR` at `cockpit/ui/dist`
when the bundled resource path is not used.

Do **not** commit:

- Apple, Windows, or Linux signing keys, certificates, or passwords
- Notarization app-specific passwords
- Updater private keys
- `.env` files with credentials

Use the OS secret store or CI secret variables at signing time. This repo stays
key-free.

## Linux

### Build deps (Debian/Ubuntu)

```sh
sudo apt update
sudo apt install -y \
  libwebkit2gtk-4.1-dev \
  build-essential \
  curl wget file \
  libxdo-dev \
  libssl-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev
```

Runtime packages for a local `.deb`: `libwebkit2gtk-4.1-0`, `libgtk-3-0`.

### Local bundle

```sh
cd cockpit
cargo build -p iv-cockpitd -p iv-cockpit-desktop --release --locked
# optional:
# cargo tauri build --bundles deb,appimage
```

Outputs, when using the Tauri bundler, land under
`cockpit/target/release/bundle/`.

### Signing / release prep (not executed here)

- `.deb`: optional `dpkg-sig` or repository metadata signing with a local GPG
  key that never enters git.
- AppImage: optional `gpg --detach-sign` of the image.
- Publish to a public apt/AppImage host only after an owner decision.

Linux desktop builds should be produced on the oldest glibc baseline you intend
to support (Ubuntu 22.04 / Debian 12 are typical WebKitGTK 4.1 baselines).

## macOS

### Build deps

- Xcode Command Line Tools (`xcode-select --install`)
- Rust stable
- Node for the UI bundle

### Local bundle

```sh
cd cockpit/ui && npm ci && npm run build
cd ..
cargo build -p iv-cockpitd -p iv-cockpit-desktop --release --locked
# optional:
# cargo tauri build --bundles app,dmg
```

### Signing / notarization prep (not executed here)

`tauri.conf.json` leaves `bundle.macOS.signingIdentity` as `null` so a local
unsigned `.app` can be produced for smoke tests.

When an owner later authorizes a signed build:

1. Install a Developer ID Application certificate in the login keychain on the
   signing machine. Do not copy the `.p12` into the repo.
2. Set `APPLE_SIGNING_IDENTITY` in the environment of the signing session only.
3. Hardened runtime + notarization (`notarytool`) using credentials stored in
   the keychain or CI secrets (`APPLE_ID`, `APPLE_TEAM_ID`, app-specific
   password or API key). Never write those values into source or docs examples
   as real secrets.
4. Staple the ticket to the `.dmg` / `.app`.
5. Gatekeeper smoke: `spctl --assess --type execute` on the signed app.

Until that owner decision, ship only local unsigned developer builds.

## Windows

### Build deps

- Microsoft C++ Build Tools (Desktop development with C++)
- WebView2 Runtime
- Rust stable MSVC toolchain
- Node for the UI bundle

### Local bundle

```sh
cd cockpit\ui && npm ci && npm run build
cd ..
cargo build -p iv-cockpitd -p iv-cockpit-desktop --release --locked
# optional:
# cargo tauri build --bundles nsis,msi
```

### Signing prep (not executed here)

`tauri.conf.json` leaves `certificateThumbprint` as `null` and
`timestampUrl` empty so local builds stay unsigned.

When an owner later authorizes Authenticode signing:

1. Use a code-signing certificate from the Windows certificate store or an HSM.
   Do not commit `.pfx` files or passwords.
2. Sign `iv-cockpit-desktop.exe`, `iv-cockpitd.exe`, and the installer with
   SHA-256 and a timestamp server chosen at signing time.
3. Verify with `signtool verify /pa`.

SmartScreen reputation is a publishing concern and stays owner-gated.

## Smoke checks after a local build

1. Launch `iv-cockpit-desktop`. The window title is **IV / The Drip**.
2. Confirm the daemon child is listening on loopback only:

   ```sh
   ss -ltnp | grep iv-cockpitd
   # expect 127.0.0.1:<port> and no 0.0.0.0 / :: / LAN address
   ```

3. Confirm `/api/health` without the launch token returns 401.
4. Quit the window and confirm the `iv-cockpitd` child exits and the port
   closes.
5. Confirm the UI bundle contains no `http://` or `https://` asset URLs.

## Explicitly out of scope

- Auto-update channels, update signatures, or update servers
- Public download pages, GitHub Releases, stores, or package registries
- Remote bind, TLS termination, phone clients, or tunnels
- Embedding secrets, API keys, or certificates in the tree
