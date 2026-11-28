# Step 2 of the bridge removal: the app server is the sync node

Spec: `docs/superpowers/specs/2026-11-26-remove-bridge-design.md` (§1–§5, §8, §11 step 2).
Tracking: #442. Branch: `refactor/server-p2p`, on top of step 1 (`refactor/framework-net`).

Each sub-step is one commit with the whole workspace building and its tests passing.

## Decisions taken here (within the spec's latitude)

- **One ALPN per protocol, always connection-shared.** `<prefix>/pair/1`,
  `<prefix>/hello/1`, `<prefix>/ws/2`. No single-stream fallback names: no peer
  speaks the old ones (spec §2). The bridge keeps building with the prefix `sapphire`.
- **Membership is per workspace.** Device ids live in each workspace's ledger, so Hello
  is per (workspace, peer). A Hello stream opens with a header naming the workspace, as a
  data stream already does (`StreamRequest`). In practice a server syncs one workspace
  (#215). The runtime stays able to sync several, which its tests rely on.
- **The relay keeps its own bridge link** (`BridgeLink::Own`) until steps 3 and 4. The
  embedding and settings pages still reach the bridge that way. Sync no longer touches it.
- **`sync.map` and `SyncRuntime::{workspaces, place}` are removed.** `workspace join`
  replaces them (spec §4).

## Sub-steps

1. **net: protocol prefix.** `Protocols::new(prefix)` validates the prefix and builds the
   three ALPNs. `IrohTransport::new` takes them. The loopback network keys its nodes by
   prefix too, so a mismatched prefix is refused, as iroh refuses it at the handshake.
   `open_hello(node, workspace)` and `Inbound::Hello(node, workspace, stream)`. Pairing
   talks about a *group* (`group_id`, `group_name`), not a workgroup. The bridge passes
   `sapphire` and ignores the workspace a Hello names.
2. **workspace + sync: the ledger's home.** `AppContext::protocol_prefix`, which defaults
   to `app_name`. `.{app}/devices/` is protected from workspace writes
   (`Error::ProtectedPath`). The sync filter keeps no conflict copies there (newest wins).
3. **server: `sync::node`.**
   - A `Node` holds the transport, the invites file (`<data dir>/invites.toml`) and the
     availability record.
   - Per synced workspace it keeps a `Membership`: ledger, own record, Hello neighbours,
     elector, roles.
   - It runs the accept loop (pair / hello / ws), the Hello loop and the availability loop.
   - `SyncRuntime` takes a node instead of a `BridgeClient`. Registration, announcements,
     tickets, `BridgeConnector`, `pending` and the reconnect loop all go.
   - `peers()` and `is_primary()` are answered locally.
   - Enabling a workspace with no ledger creates one holding this device.
4. **server-api 8.0.0.** Adds `device.list` / `invite` / `retire` / `restore` / `set`,
   `workspace.join` and `sync.peers` (with the types moved over from bridge-api). Removes
   `sync.map`. `SyncStatus.bridge_available` becomes `endpoint_up`.
5. **CLI.** `device invite|list|retire|restore|set`, and
   `workspace join <ticket> [dir] [--as <name>]`. With no server running, the ledger
   commands work on the files directly.
6. **Builders and tests.**
   - `AppServer::p2p()` (feature `p2p` → `sapphire-framework-net/iroh`) and
     `AppServer::sync_over(transport)` for loopback fixtures. `sync_via_bridge` is removed.
   - The server's tests, and sapphire-sync's e2e tests, run two or three servers on one
     `LoopbackNetwork`. The bridge dev-dependency is dropped.
7. **`device import-workgroup`** (spec §7). Then CHANGELOG and ARCHITECTURE.
