# MailSpace

MailSpace is a multi-account IMAP mail client under development. This repository contains the desktop application and a reusable Rust mail core. See [architecture](docs/architecture.md), [implementation plan](docs/superpowers/plans/2026-12-28-mailspace.md) and [current status](docs/status.md).

## Development

Requirements: Node.js 20+, pnpm 10+, Rust stable, and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.

```sh
pnpm install
pnpm tauri dev
```

`pnpm dev` opens a browser UI preview; mail access requires the Tauri app. Build a desktop installer with `pnpm tauri build`. The generated installers appear in `src-tauri/target/release/bundle/`. Run `pnpm test` and `cargo test -p mailspace-core` before release.

No account credentials are bundled with the project. Test a real server by adding your own IMAP account in the desktop app. Passwords and OAuth refresh tokens are stored in the operating system keyring; SQLite stores account settings and message metadata. MailSpace supports IMAP LOGIN over TLS or STARTTLS and app passwords. This development branch also contains Google OAuth2/XOAUTH2 support; the Google button is only shown when a Desktop OAuth Client ID has been configured at build time with `MAILSPACE_GOOGLE_CLIENT_ID`. No Client Secret is needed. A configured ID does not replace Google's OAuth consent screen setup, test-user access, or any verification Google requires for the Gmail scope.

See [mail server discovery](docs/mail-discovery.md) for provider data, network discovery, privacy, and remaining limitations.
