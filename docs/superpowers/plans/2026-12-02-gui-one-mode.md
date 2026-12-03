# Step 4 of the bridge removal: the GUI talks to its app server alone

Spec: `docs/superpowers/specs/2026-11-26-remove-bridge-design.md` (§5, §9, §11 step 4).
Tracking: #442. Branch: `refactor/gui-one-mode`, on top of step 3 (`refactor/server-embed`).


## Decisions taken here (within the spec's latitude)

- **`gui.*` moves to the app server.** It was the bridge's last setting family the apps read.
  Its scope is the workspace (synced, as the workgroup's was), and a device may override it
  (`overridable`), as before. Nothing carries over from the bridge's files: set it again.
- **The relay goes now, not in step 6.** Once the GUI stops asking the bridge, nothing calls
  `bridge.*` / `embed.settings` through the app server, and `config.*` has one owner. So
  `relay.rs`, `BridgeConnector`, `AppServer::bridge_connector` and the two-owner merge of
  `config.*` are removed here. `workspace show` loses its workgroup half.
- **`bridge/desktop` goes with `bridge_window`.** The spec removes `bridge_window` and
  `app::run_bridge` in this step; `sapphire-bridge-desktop` is their only user, so it is
  deleted here (with its jobs in `release-bridge.yml`), ahead of the rest of the bridge in
  step 6. The headless `sapphire-bridge` keeps building for apps not moved yet.
- **The Embedding page reads `embed.info`.** It shows which slot is active and why, and the
  Embedding section's settings (now the app server's) below it. `embed.settings` is not
  re-created on the server.
- **Devices** lists `device.list` (retired ones included, with restore) with the connection
  state and roles of `sync.peers`. Invite shows the ticket as text and as a QR code
  (corundum's `qr-code`). Joining with a ticket is on the Workspaces page: it brings a
  workspace here, which is what a join is now. The Workgroup page goes.
- **Network** is the schema page of the `Network` section, listed under Sync.
- **`server.info` is not extended.** The GUI asks `sync.peers`, `device.list` and
  `embed.info` itself; the CLI's `status` already prints sync's state. Folding them into
  `StatusReport` would add nothing either reads.
- `update --no-bridge` and `update_bridge` stay until step 6, with the bridge package.

## Sub-steps

All of it went in as one commit: once `gui.*` is the server's, the server's `config.*`
tests have no bridge key left to merge, the GUI's tests reach the bridge through the relay
until the GUI stops asking it, and the mobile host loses the bridge with the GUI's
dependency on it.

1. **server: `gui.*`, no relay.** The defs move into the server's registry (`Workspace`,
   overridable). `relay.rs`, `BridgeConnector`, `AppServer::bridge_connector`,
   `sync::testing::StubBridge` and the merge in `config_methods` go; `<app> config` loses
   `--workgroup` and its bridge lines, and calls `config.*` directly (the server no longer
   depends on `sapphire-framework-bridge-client`, which its tests keep as a typed config
   client until step 6). The test fixtures stop starting bridges.
2. **GUI: one mode.**
   - Client: one connection; `Snapshot { server, fetched }`. `ServerState` gains `devices`,
     `peers` and `embed` (each `None` when the server does not answer it) and `gui`.
   - Commands: `WorkspaceJoin`, `DeviceInvite` / `Retire` / `Restore` / `PrioritySet` on
     `device.*`; `ConfigLoad` / `ConfigWrite` on the app server's `config.*` (scopes Device
     and Workspace); `Restart` (the app server); `ServiceInstall` (the app server). Gone:
     `WorkgroupCreate` / `Join`, `WorkspaceMap`, everything aimed at the bridge.
   - Views: Devices, Embedding, Network as above; Appearance writes the workspace scope;
     health and the banner have one process. Gone: `BridgePages`, `ClientMode`,
     `bridge_window`, `bridge_summary`, `platform::bridge_exe`, `app::run_bridge`,
     `Settings::for_bridge`, the Workgroup page.
   - `bridge/desktop` is deleted, with its release jobs.
3. **mobile.** `start_services` starts the app server alone; `prepare_dirs` stops setting
   the bridge's directory; the `mobile` features drop `sapphire-framework-bridge`.
4. CHANGELOG and ARCHITECTURE.

## As built (notes for the steps after this one)

- The Devices page shows a workspace's ledger once it syncs (or has more than this device);
  `device.list` refused (no ledger) reads as nothing to show, as does `sync.peers` for a
  workspace that does not sync.
- Joining on the Workspaces page asks for an empty folder on a desktop; without a folder
  dialog (a phone) it takes a folder name in the app's storage.
- The settings types (`Scope`, `Process`, `SettingDef`, `ConfigFieldErrors`…) are still
  `sapphire-framework-bridge-api`'s; `Scope::Workgroup` and `Process::Bridge` are never
  produced any more and go with the crate in step 6.
- `update --no-bridge` and `update_bridge` stay until step 6, with the headless bridge.
- Not checked on a phone, Windows or macOS.
