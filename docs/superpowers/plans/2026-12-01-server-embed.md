# Step 3 of the bridge removal: the embedder in the app server

Spec: `docs/superpowers/specs/2026-11-26-remove-bridge-design.md` (§6, §8, §11 step 3).
Tracking: #442. Branch: `refactor/server-embed`, on top of step 2 (`refactor/server-p2p`).

## Decisions taken here (within the spec's latitude)

- **The hook's trait is in `sapphire-framework-workspace`**, re-exported by
  `sapphire-framework-server`: the open workspace's search and its embedding pass use the
  provider, and the server depends on the workspace crate, not the other way round.
- **`gui.*` stays the bridge's until step 4.** The Appearance page writes it in the workgroup
  scope. `config.*` therefore still merges the bridge's entries, minus `net.*` and `embed.*`,
  which are this server's alone.
- **`net.bind_port` is not added**: the setting the spec lists does not exist today, and this
  step only moves keys (#441 redesigns them). `net.wake_on_sync` and `net.embedded_relay` are
  not moved.
- **The wire types** (`EmbedModelInfo`, `QType`, the settings' types) stay defined in
  `sapphire-framework-bridge-api`, re-exported by `sapphire-framework-server-api`, until
  step 6 deletes that crate.
- **The bridge binaries stop embedding.** Nothing asks them: every app's vectors come from its
  own server.

## Sub-steps

1. **Settings.** `net.*` (device; relays also in the workspace) and `embed.*` (device and
   workspace; the key a secret) in the app server's registry. The endpoint binds with the
   device's `[net]` merged with the workspace's.
2. **The hook.** `EmbedProvider` / `EmbedSource` in the workspace crate replace
   `BridgeEmbedder`. The server resolves `embed.*` to a configuration, builds the provider
   with an `EmbedFactory` (`AppServer::embed_factory`; `embed_provider` for a fixed one) and
   rebuilds it when the settings change. `embed.info` answers from it.
3. **`sapphire-framework-embed`** (renamed from `-bridge-embed`), facade feature `embed`.
   Default model cache: the Hugging Face cache on desktop, the app's own on a phone.
4. CHANGELOG, ARCHITECTURE.

## As built (notes for the steps after this one)

- The GUI's Embedding page and the relayed `embed.settings` family still reach the bridge,
  where they now change nothing an app uses; the page is step 4. Until then the settings are
  edited with `<app> config`.
- A change of the workspace's `net.*` is not marked as pending a restart: the registry marks
  a key's home scope, the device.
- A secret raises no change signal, so the embedder also looks every 5 seconds.
- Nothing is carried over from the bridge's `[net]` / `[embed]` (one user, by hand).
