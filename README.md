# MailSpace

MailSpace is a multi-account IMAP mail client under development. This repository contains the desktop application and a reusable Rust mail core. See [architecture](docs/architecture.md), [implementation plan](docs/superpowers/plans/2026-12-28-mailspace.md) and [current status](docs/status.md).

## Development

Requirements: Node.js 20+, pnpm 10+, Rust stable, and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.

```sh
pnpm install
pnpm tauri dev
```

`pnpm dev` opens a browser UI preview; mail access requires the Tauri app. Build a desktop installer with `pnpm tauri build`. The generated installers appear in `src-tauri/target/release/bundle/`. Run `pnpm test` and `cargo test -p mailspace-core` before release.

No account credentials are bundled with the project. Test a real server by adding your own account in the desktop app. Passwords, Google refresh tokens and the local database key are stored in the operating system credential store. SQLCipher encrypts the database, including account metadata, message listings, cached MIME bodies, search data and journal files. Existing plaintext databases are migrated on startup after a verified encrypted copy is created.

MailSpace keeps IMAP LOGIN over TLS or STARTTLS and app passwords for other providers. Google accounts use OAuth2 PKCE and the Gmail API with the `gmail.readonly` scope; server flag changes are disabled for these accounts. The bundled Desktop Client ID is public. Google's Desktop client secret is supplied to the CI build through a GitHub Actions secret and embedded in the installer; desktop clients cannot keep it confidential, so PKCE still protects each authorization code. A configured client does not replace Google's OAuth consent screen setup, test-user access, or verification requirements. See [Google setup](docs/google-oauth-setup.md).

See [mail server discovery](docs/mail-discovery.md) for provider data, network discovery, privacy, and remaining limitations.

Security details: [threat model](docs/security-architecture.md), [testing guide](docs/security-testing.md), [privacy policy draft](PRIVACY.md), and [vulnerability reporting](SECURITY.md).
