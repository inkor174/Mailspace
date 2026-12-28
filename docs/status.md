# Current implementation status

## Implemented in source

- Tauri 2 desktop shell and a Fluent UI React layout with light/dark theme, responsive panels, empty states and keyboard-accessible controls.
- Manual IMAP account setup with conservative domain settings, TLS/STARTTLS connection test before saving, secure OS keyring storage and SQLite metadata.
- Multiple accounts, disconnect/reconnect, local purge, bounded first sync, per-mailbox UIDVALIDITY cursor and incremental header retrieval.
- Unified INBOX listing, account filters, sender/subject search, on-demand MIME body and attachment download, and read/flag commands.
- HTML sanitization, isolated iframe rendering, blocked remote resources, explicit attachment downloads.
- Frontend tests, Rust unit tests and GitHub Actions workflow.

## Still required before a product release

- Compile a Tauri desktop build. Rust-core tests pass in GitHub Actions on Linux. The current Windows host lacks `link.exe` and Windows SDK; a pre-existing Visual Studio Installer process blocked the attempted Build Tools installation.
- Test against real IMAP servers and add automated protocol fixtures.
- IMAP IDLE and periodic background synchronization with reconnect/backoff.
- Full folder discovery/sync, robust MIME previews and attachment detection, remote flag/deletion reconciliation, and body search.
- OAuth2 registrations and flows for providers that reject password login.
- Authenticated web backend, mobile adapters, platform builds, signing, packaging and release testing.

The frontend test and build results do not prove that the desktop IMAP path works. Do not treat this repository as a finished commercial mail client yet.
