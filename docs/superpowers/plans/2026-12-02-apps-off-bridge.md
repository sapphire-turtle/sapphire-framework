# Step 5 of the bridge removal: the apps sync on their own

Spec: `docs/superpowers/specs/2026-11-26-remove-bridge-design.md` (§5, §6, §11 step 5).
Tracking: #442. Framework branch: `refactor/apps-off-bridge`, on top of step 4
(`refactor/gui-one-mode`). Each app: a branch `refactor/off-bridge` in its own repository.

## Decisions taken here (within the spec's latitude)

- **The framework loses what only the apps still reached the bridge through.** The MCP tool
  `workgroup_show` (with `ToolContext::bridge`, `mcp::Error::Bridge` and the MCP crate's
  bridge-client dependency), `update_bridge` and `update --no-bridge`, and `bridge` in the
  facade's `native`. An app no longer updates a bridge it does not use. The facade's `bridge`
  feature and the headless bridge stay until step 6.
- **The apps are written against the release that will carry steps 1–5** (framework 0.30,
  server-api 9). Until it is published they are built against this repository through a
  `[patch.crates-io]` passed on the command line (not committed), on a scratch copy whose
  versions are bumped as release-plz will bump them. Their PRs wait for that release.
- **`embed` where an app searches by meaning:** sapphire-journal (`entry search --semantic`,
  `workspace_search`) and sapphire-agent (`workspace_search`'s `semantic` mode). The others
  search their files' text only, as before, and do not take the embedder's weight. An app can
  opt in later. The factory is mounted on the serving path only, beside `p2p()`.
- **sapphire-agent's `placement`** asks its `SyncRuntime` (`this_device`, `is_primary`,
  `peers`) and drops its `BridgeClient`.
- `SyncStatus::bridge_available` and the rest of server-api's bridge remnants go in step 6.

## Sub-steps

1. **framework:** the removals above; sapphire-sync (`sync/`) drops the facade's `bridge`
   and the bridge's update; docs and comments of sync say it syncs on its own.
2. **apps**, one commit each: dependency bump; `sync_via_bridge()` / `BridgeConnector` →
   `p2p()`; `embed` (journal, agent); no `update_bridge`; `workgroup_show` out of the tool lists;
   README / design docs: no Sapphire Bridge to install, `device` / `workspace join` instead of
   `sapphire-bridge workgroup|device|embedding`.
   - sapphire-journal, sapphire-ledger, sapphire-timer, sapphire-tally, sapphire-agent.
   - Their CHANGELOGs are written by hand at release, as before; nothing is added here.
