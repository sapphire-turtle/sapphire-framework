<img src="docs/icon.svg" alt="" width="72" height="72">

# sapphire-sync

[English](README.md) | [日本語](README.ja.md)

## What this is

sapphire-sync is a peer-to-peer file-sync application built on
[sapphire-framework](https://github.com/sapphire-turtle/sapphire-framework). It is the
smallest useful app the framework can carry: a sync-only reference app, in the
Syncthing style — `serve` runs the embedded server, and every other subcommand
is a one-shot client that talks to that server over the local IPC endpoint. A
bare invocation prints the help.

## Install

Install **one** of the two editions. Both put the same command, `sapphire-sync`, on
PATH: the desktop app's binary also runs every command of the headless one (`serve`,
`status`, `sync`, `workspace`, …), so it is a superset of it.

| Edition | For | How |
|---|---|---|
| Desktop app (`sapphire-sync-desktop`) | Everyday use, with the GUI | Installer for Windows, macOS and Linux |
| Headless (`sapphire-sync-headless`) | Hosts and servers without a GUI | Install script, cargo-binstall or cargo |

Installing both leaves two `sapphire-sync` commands; `sapphire-sync status` warns
when the one on PATH is not the one you ran.

### Desktop app: installer

Download the installer for your platform from [sapphire-framework's latest release](https://github.com/sapphire-turtle/sapphire-framework/releases/latest):
`sapphire-sync-desktop_<version>_x64-setup.exe` (Windows), `sapphire-sync-desktop_<version>_aarch64.dmg` (macOS) or
`sapphire-sync-desktop_<version>_x86_64.AppImage` (Linux). It puts `sapphire-sync` on your `PATH` and keeps itself up to
date; its first start asks to keep the app server running in the background, for the MCP
server and HTTP clients while the window is closed.

### Headless: install script

```sh
# Linux, macOS
curl -fsSL https://raw.githubusercontent.com/sapphire-turtle/sapphire-framework/main/install/install.sh | sh -s -- sync
```

```powershell
# Windows
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/sapphire-turtle/sapphire-framework/main/install/install.ps1))) sync
```

This installs `sapphire-sync` into `~/.local/bin`, checking each download's SHA-256 and signature first. See the
[install script's README](https://github.com/sapphire-turtle/sapphire-framework/tree/main/install)
for the options.

### Headless: cargo-binstall or cargo

```sh
cargo binstall sapphire-sync-headless
# or build it
cargo install sapphire-sync-headless
```

Either installs the `sapphire-sync` binary. (0.13 to 0.14 were published as the
`sapphire-sync` crate.)

## Quick start

```console
$ sapphire-sync workspace init --sync ~/Documents/notes
$ sapphire-sync serve &             # this host's sync node
$ sapphire-sync device invite       # a ticket for another device
```

On the other device, `sapphire-sync workspace join <ticket> ~/Documents/notes` pairs
with this one and brings the workspace there; `sapphire-sync device list` shows the
workspace's devices. Its framework verbs are `serve`, `status`, `service`, `update`,
`workspace`, `device`, `api-key` and `config`.

## How the pieces fit

This repository ships one command, `sapphire-sync`, in two editions — the
headless one and the desktop app, which runs the same commands: the app server
plus the CLI. Run exactly one `sapphire-sync serve` per host: it is this host's
sync node, with its own iroh endpoint and key (`<data dir>/node.key`). The server
serves one workspace at a time (`workspace select` switches it); the `SyncRuntime`
mounts its replica and syncs it with the devices of the workspace's ledger
(`.sapphire-sync/devices/`); the app itself implements nothing of the replication
engine.

## Status output

`sapphire-sync status` prints the framework's rows (app, version, endpoint) plus
this app's per-workspace rows — one line per synced workspace, rendered from the
live `SyncRuntime`.

## `.sapphireignore`

A `.gitignore`-style file that lives *inside* the workspace and is synced like any
other file. Built-in rule: the ignore file's own conflict copies
(`.sapphireignore.conflict-*`) stay excluded, so conflict noise never propagates.

## Conflicts

Concurrent edits resolve by keeping both versions: the loser is written beside
the winner as `<stem>.conflict-<replica-id>-<counter>.<ext>`. Nothing is
overwritten; conflicts are resolved by hand, the Syncthing way.

## The "no server is running" contract

One-shot verbs never start the daemon. When no server is listening they print
`no sapphire-sync server is running` and exit 1.

## Desktop app

`sapphire-sync-desktop` is the desktop edition. Its binary is also the CLI: run
bare it opens the window, and with a subcommand (`serve`, `status`, `sync`, …) it
does what `sapphire-sync` does. The window is a GUI client of the installed
services: it shows the framework's sync panel and never runs a server
itself, so closing the window does not stop sync.

On Windows it renders with Vulkan, because the DX12 device is lost whenever a
Remote Desktop session reconnects; elsewhere wgpu picks its usual backend. Set
`WGPU_BACKEND` to override this. If the app crashes at start on Windows (a
Vulkan overlay layer can do that), run it with `WGPU_BACKEND=dx12`.

## Links

- [sapphire-framework](https://github.com/sapphire-turtle/sapphire-framework) — the
  framework this app builds on
- [CONTRIBUTING.md](CONTRIBUTING.md) — how to contribute to sapphire-sync

## License

Licensed under either of [MIT](../LICENSE-MIT) or [Apache-2.0](../LICENSE-APACHE) at your option, like the framework
(sapphire-sync is part of its repository, #394).
