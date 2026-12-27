# MailSpace

MailSpace is a multi-account IMAP mail client under development. This repository contains the desktop application and a reusable Rust mail core. See [architecture](docs/architecture.md), [implementation plan](docs/superpowers/plans/2026-12-28-mailspace.md) and [current status](docs/status.md).

## Development

Requirements: Node.js 20+, pnpm 10+, Rust stable, and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.

```sh
pnpm install
pnpm tauri dev
```

`pnpm dev` opens a browser UI preview; mail access requires the Tauri app. Build a desktop installer with `pnpm tauri build`. The generated installers appear in `src-tauri/target/release/bundle/`. Run `pnpm test` and `cargo test -p mailspace-core` before release.

No account credentials are bundled with the project. Test a real server by adding your own IMAP account in the desktop app. Credentials are stored in the operating system keyring; SQLite stores account settings and message metadata. The current build supports IMAP LOGIN over TLS or STARTTLS and app passwords. Provider OAuth2 flows have not been implemented.
