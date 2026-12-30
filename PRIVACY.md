# MailSpace privacy policy draft

MailSpace is a local-first desktop mail client. It connects directly to configured mail providers. MailSpace does not operate a central mail-processing service, does not receive your mailbox contents, and has no built-in analytics or telemetry service.

The app stores account settings, message listings, labels, search data, and optionally cached message bodies and attachments in an encrypted local SQLCipher database. Passwords, Google refresh tokens, and the database key are stored in the operating system credential store. Access tokens are used in memory when calling the provider. Google accounts request `gmail.readonly`, `openid`, and `email` for reading Gmail and verifying the selected account. The app does not request Gmail send, delete, or modify permissions.

Provider discovery sends an email **domain**, not the complete address or password, to the provider's Autoconfig endpoint or Thunderbird ISPDB when needed. DNS lookups and server probes may also disclose the domain to your network or DNS resolver. Google OAuth, public-key retrieval, Gmail API requests and revocation go directly to Google. IMAP connections go directly to your selected mail server. No email contents or credentials are sent to MailSpace hosting.

Remote images and active content in received HTML mail are blocked by default. External links show their actual domain and require confirmation before opening in the system browser.

You can disable local body caching, choose a retention period, clear cached bodies per account, remove an account and its local data, or revoke Google access from Security & Privacy settings. Local metadata remains until the account is removed. Deleting files or migrating a plaintext database cannot guarantee physical erasure from SSDs, backups, or operating-system snapshots. Your mail provider retains its own copy according to its policies.

This document is a draft for the repository owner to review before public distribution. Contact and jurisdiction-specific legal details must be added by the owner.
