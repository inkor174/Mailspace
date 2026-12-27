# Architecture

The desktop app has three layers:

1. `src/`: React, Fluent UI, TanStack Query, Zustand, and Zod. It owns presentation and input validation, not IMAP credentials.
2. `src-tauri/`: Tauri 2 commands. It owns OS paths and command exposure.
3. `crates/mailspace-core/`: IMAP, MIME parsing, SQLite and secure credential access. Accounts and mailboxes have stable IDs; message identity is `(account_id, mailbox, uidvalidity, uid)`.

Each account syncs independently. The sync cursor is per mailbox. UIDVALIDITY changes invalidate cached messages for that mailbox; subsequent sync uses the new epoch. Initial sync is bounded by the chosen history depth. Message bodies and attachments are fetched on demand. Unified Inbox queries cached INBOX rows across all enabled accounts and sorts them by date. A background scheduler and IDLE subscriptions are planned after manual sync is verified against real servers.

The browser cannot open IMAP TCP sockets. A future web deployment needs a separate authenticated server built on the core's mail services, encrypted server-side secrets, tenancy boundaries, rate limits and audit controls. A Tauri mobile adapter needs platform secure-store support and lifecycle-aware scheduling. Those are separate release targets and are not represented as working in this repository yet.

Authentication starts with IMAP LOGIN for servers that permit it, including app passwords. OAuth2 is a provider-specific integration and must not be presented as working until consent, refresh and token storage are implemented. The account form allows manual host, port and encryption. Automatic settings are a conservative mapping for known domains; unknown domains require manual confirmation.

HTML mail must be sanitized and isolated before rendering. Remote images are blocked by default. Attachment downloads require an explicit action. Do not log secrets, raw messages or full provider error responses.
