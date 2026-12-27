# MailSpace implementation plan

## Scope and order

The requested product spans desktop, mobile and web. Ship testable slices: desktop IMAP reading first, then account background sync, OAuth2 and protocol coverage, web service, mobile adaptation and release hardening. Do not claim a target supported before building and testing it.

## Modules and interfaces

- `crates/mailspace-core/src/model.rs`: account, message, folder and connection types shared through Tauri serialization.
- `crates/mailspace-core/src/store.rs`: SQLite schema, account and message queries, UID cursor, transactional deletion.
- `crates/mailspace-core/src/imap.rs`: connection test, folder discovery, UID-based synchronization, MIME and attachment retrieval.
- `crates/mailspace-core/src/lib.rs`: public application service coordinating the keyring, store and IMAP.
- `src-tauri/src/lib.rs`: narrow Tauri commands calling the core.
- `src/lib/api.ts`: typed Tauri bridge.
- `src/components/`: account setup, folder navigation, message list and reader.

## Delivery tasks

1. Create monorepo, build scripts and Tauri shell. Verify TypeScript build and Rust check.
2. Define schema and tests for account/message persistence, UIDVALIDITY reset and account removal.
3. Implement implicit TLS connection and login test. Add STARTTLS, timeouts, redacted errors and reconnection tests.
4. Implement conservative provider discovery, manual configuration and OS keyring storage. Test failed connection leaves no account.
5. Implement per-account folder discovery and bounded UID synchronization. Test idempotency, flags, UIDNEXT and independent account failures.
6. Implement MIME parsing and on-demand body and attachment retrieval. Test multipart, charset and unsafe attachment names.
7. Build Fluent light/dark three-column UI with unified filters, search, empty/error/loading states and account controls.
8. Add scheduler plus IMAP IDLE with reconnect and polling fallback. Test multiple accounts and offline recovery.
9. Add provider OAuth2 flows using official registrations and secure refresh tokens. Test expiry/revocation.
10. Add authenticated web backend with encrypted secrets and tenancy isolation; add mobile secure-store adapters. Run platform builds.
11. Add integration fixtures and opt-in real-account checks; package and sign releases with GitHub Actions.

## Review focus

- A server changes UIDVALIDITY after a full mailbox reset.
- Two folders contain the same Message-ID but different copies.
- A provider rejects ordinary passwords and requires OAuth2 or an app password.
- A MIME part has a malformed filename or charset.
- An account fails while other accounts continue syncing.
