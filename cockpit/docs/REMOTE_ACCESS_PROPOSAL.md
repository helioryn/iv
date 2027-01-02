# IV remote-access design proposal (P3-S6)

**Status: proposal only. Zero remote implementation in this slice.**

IV remains **local-only** until the owner approves a concrete remote-access
design. This document does not authorize a non-loopback bind, a TLS listener,
phone access, a tunnel daemon, or any public surface.

Current approved posture (P3-S2 through P3-S6):

- `iv-cockpitd` binds `127.0.0.1` only
- per-launch token sent in a header, and an origin check pinned to the daemon's own port
- desktop host auto-starts that same loopback daemon and shuts it down gracefully on exit
- no telemetry, accounts, cloud relay, or auto-updater
- the Rust context drip (`drip/`) stays off the network

Remote access is **amber** when confined to a private network with a written
auth plan. **Public exposure is red** and stays blocked.

## 1. Goals and non-goals

Goals of a future remote slice, if the owner wants one:

- Reach the same cockpit daemon from another device the owner controls
- Keep receipts, permission modes, and review gates intact
- Avoid putting model-provider keys or GitHub tokens into IV

Non-goals for any first remote slice:

- Public internet listener or "open the port on the router"
- Cloud relay, hosted accounts, or multi-tenant service
- Adding TLS, JWT, or Noise to the context drip
- Auto-exposing the desktop app or daemon on LAN/`0.0.0.0`
- Replacing harness bring-your-own auth

## 2. Assets and trust boundaries

| Asset | Why it matters |
| --- | --- |
| Cockpit API + event stream | Can start harnesses, commit, push, open PRs, change permission modes |
| Worktrees and `$IV_HOME` | Source, SQLite state, local tokens |
| Per-launch daemon token | Bearer capability for the loopback API |
| Harness credentials | Stay in each harness; IV must not copy them |
| `gh` auth | User's existing GitHub session; IV shells out, never stores the token |

Trust boundaries today:

1. Local user session on the machine that runs IV
2. Loopback HTTP between UI/desktop webview and `iv-cockpitd`
3. Harness subprocesses with the user's filesystem rights (worktree is not a kernel sandbox)

A remote design adds a fourth boundary: **another device and the path between
them**. That path is untrusted until authenticated and encrypted.

## 3. Threat model

Assumed attacker capabilities:

- Other hosts on the same LAN or café Wi-Fi
- A stolen phone or laptop that once had a pairing
- Malware on the client device reading local storage
- Cross-site requests from a browser on the daemon machine (already mitigated
  on loopback by token + origin check)
- Accidental bind to `0.0.0.0` during development

Out of scope for the first remote design:

- Nation-state endpoint compromise of the daemon host
- A malicious harness the user chose to run with Full access

Threats a remote design must answer:

| Threat | Required control |
| --- | --- |
| Unauthenticated client calls the API | Mutual pairing; reject missing/invalid credentials |
| Token sniffed on the LAN | Encrypt the path (SSH, Tailscale WireGuard, or TLS) |
| Stolen long-lived token | Short-lived sessions, revoke, device list |
| CSRF / confused deputy from a browser | Origin allow-list; no cookie auth without CSRF tokens |
| Public scan finds an open port | Default deny; no public bind |
| Hand-rolled TLS or auth crypto | Forbidden; use an established TLS terminator |
| Remote client escalates to Full access silently | Same daemon policy engine; amber/red still named |
| Logs leak tokens or home paths | Existing redaction gate before persistence |

## 4. Option A — private network (recommended first)

Keep `iv-cockpitd` on `127.0.0.1`. Reach it only through a tunnel the owner
already trusts.

### A1. SSH local forward

```text
ssh -N -L 8787:127.0.0.1:8787 user@daemon-host
```

The remote browser or phone then opens `http://127.0.0.1:8787` **on the client**,
which is the SSH tunnel, not a new IV listener.

Properties:

- IV code stays unchanged and loopback-only when the forward uses the daemon's own port
- Authn is the user's existing SSH keys
- Encryption is SSH, outside IV
- No IV pairing UI required for a first experiment

Limits:

- Phone SSH clients are clumsy
- Port-forward is easy to misconfigure (`-R` / gateway ports)
- No IV-level device revoke beyond SSH key revoke
- The daemon only accepts its own origin, so a different local port is refused

### A2. Tailscale / similar mesh

Install Tailscale (or equivalent) on daemon host and client. Prefer
**Tailscale Serve / SSH** to loopback rather than binding IV to the tailnet IP.

Properties:

- WireGuard encryption and device identity outside IV
- Works for a phone on the same tailnet
- IV still binds loopback only if Serve proxies to `127.0.0.1`

Limits:

- Adds a third-party control plane the owner must accept
- A tailnet hostname would need an explicit origin allow-list in the daemon
- Tailnet ACLs become part of the security boundary
- Still needs the per-launch (or paired) cockpit token so a tailnet peer
  cannot call the API anonymously

**Recommendation:** if remote access is approved later, start with Option A.
It keeps IV local-only at the process boundary and puts encryption/authn in
tools built for that job.

## 5. Option B — self-hosted auth + TLS (later, separately gated)

Only if the owner rejects a private-network path and still wants IV to accept
remote clients directly.

Required shape:

- A reverse proxy or dedicated terminator (outside the context drip) holds certificates
  and speaks TLS to clients
- `iv-cockpitd` remains on loopback; the terminator is the only remote listener
- Pairing ceremony issues a device credential stored in the OS keychain
  (keychain integration is itself amber)
- Short-lived session tokens; refresh requires the paired device key
- Explicit allow-list of origins; default deny
- Bind address defaults to off; enabling remote is an owner-named amber action
- Public DNS / WAN bind remains red

This option is more product-complete for a phone UI, and more dangerous. It
needs its own slice, threat review, and owner decision. It is **not** started
by accepting this proposal.

## 6. Auth and pairing sketch (future)

If a later slice implements pairing, the minimum ceremony is:

1. Daemon host shows a one-time pairing code (or QR) on the already-local UI
2. Client proves possession of that code over the encrypted path
3. Host records a device id + public key; private key stays on the client
4. Subsequent sessions use the device key to mint a short-lived API token
5. Local UI lists devices and can revoke one without rotating every client
6. Pairing codes expire quickly and are single-use

Until that exists, remote clients must not reuse a copied per-launch stdout
token as a long-lived password.

The current per-launch token is a **local** capability. It is not a remote
auth protocol.

## 7. TLS termination

Rules that stay in force:

- No TLS, certificate parsing, or JWT in the context drip
- No TLS listener inside `iv-cockpitd` in the current local slices
- If Option B is ever approved, terminate TLS in a best-fit component
  (reverse proxy, or an established Rust TLS crate) after a separate review
- Certificates and private keys never enter git, context packs, or event logs

Loopback HTTP on `127.0.0.1` remains acceptable for the local desktop/web UI
because the path does not leave the machine.

## 8. Red / amber boundaries

| Action | Tier | Notes |
| --- | --- | --- |
| Loopback UI/desktop as shipped in S2–S6 | amber (already approved for local slices) | `127.0.0.1` + token + origin check |
| Document this proposal | amber (this slice) | No listener added |
| SSH/Tailscale to loopback, owner-operated | amber | IV still local-only; owner runs the tunnel |
| IV binds a tailnet/LAN address | amber | Requires named owner approval + auth plan |
| IV ships its own TLS terminator | amber | Separate slice |
| OS keychain for device keys | amber | Secrets integration |
| Public bind, cloud relay, open WAN port | **red** | Do not implement |
| Expose or copy harness/`gh` secrets | **red** | Do not implement |
| Auto-merge or skip review because a client is remote | **red** | Same merge gate |

## 9. What this slice does **not** build

Confirmed absent from P3-S6:

- No `--bind 0.0.0.0` path
- No TLS certificates or HTTPS listener
- No pairing service, QR login, or device database
- No Tailscale/SSH helper daemon inside IV
- No phone client
- No change to the context drip in `drip/`

The desktop client loads `http://127.0.0.1:<port>/` only. Navigation to any
other origin is refused.

## 10. Open owner decisions

1. **Stay local-only** through desktop packaging, with remote still deferred?
   (This proposal's default.)
2. If remote is wanted later, is **Option A** (SSH and/or Tailscale to
   loopback) acceptable as the first path?
3. Is a third-party mesh control plane acceptable, or must the path be
   owner-operated SSH only?
4. Is **Option B** (self-hosted auth + TLS terminator) ever desired, knowing
   it is a separate amber slice and public exposure stays red?
5. Should a future phone UI be a browser on the tunnel, or a native client?
6. Who may approve a new paired device — owner only, or a delegated roster
   role?
7. Desktop packaging platform order (macOS / Linux / Windows) remains a
   separate S6 owner question; it does not unlock remote access.

## 11. Confirmation

**IV remains local-only until the owner approves a concrete remote-access
design.** P3-S6 adds a desktop wrapper and this written proposal. It does not
implement remote access.
