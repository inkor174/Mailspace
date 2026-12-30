# Security architecture and threat model

## Data flow

MailSpace uses a Tauri WebView for UI and a Rust core for credentials, SQLite, IMAP and Gmail API calls. The WebView never receives passwords or refresh tokens after account setup. Account passwords, Google refresh tokens and the SQLCipher key are stored under distinct operating-system credential entries. The app has no mail-processing backend or telemetry endpoint.

Google's Desktop OAuth client secret is supplied through GitHub Actions at build time and embedded in the binary because Google's token endpoint requires it for this client. Desktop apps cannot keep this value confidential; PKCE, state and nonce protect individual sign-in sessions. It is not a user password, refresh token or server-side OAuth secret.

| Request | Purpose | Data sent |
| --- | --- | --- |
| Google authorization, token, public-key and revocation endpoints | Sign-in, ID-token verification, refresh and revoke | OAuth codes or tokens, selected account hint |
| Gmail API | Read mail, labels, search and history | Access token, Gmail queries and message IDs |
| Provider Autoconfig, Microsoft Autodiscover, Thunderbird ISPDB | Find IMAP settings | Domain only; Autodiscover uses a generic address |
| DNS SRV/MX and TLS server probes | Find and validate mail host | Domain and connection metadata, no credentials |
| Configured IMAP server | Read or modify non-Gmail mail | Credentials after TLS verification, selected messages |

## STRIDE review and priority

| Priority | Risk | Mitigation or current state |
| --- | --- | --- |
| Critical | Plaintext local mail metadata in older builds | SQLCipher migration exports into a verified encrypted database before replacing the original. The database key is held by the OS credential store. Physical remnants on SSDs and snapshots remain outside app control. |
| High | OAuth callback spoofing or wrong account | Random loopback port, PKCE S256, state, timeout, nonce, Google ID-token signature/audience/issuer verification, and account match. |
| High | Excessive Gmail permission | New accounts request Gmail read-only. IMAP accounts for other providers keep their existing authentication. |
| High | Malicious message HTML, link phishing and tracking | DOMPurify, sandboxed iframe, strict CSP, no remote images or active content, actual link domain and confirmation in the system browser. |
| High | Malicious MIME or attachment | Size and nesting limits, bounded attachment names, no automatic opening. More adversarial MIME fuzzing is still needed. |
| Medium | Discovery SSRF or DNS rebinding | Public-IP filtering, pinned HTTPS resolution, no redirects, TLS verification, bounded XML and explicit confirmation for uncertain hosts. Explicit local-network corporate IMAP access is not implemented yet. |
| Medium | Token or key theft by same-user malware | OS credential store isolates app secrets from ordinary files, but same-user malware or a compromised OS remains out of scope. |
| Medium | Denial of service from large or repeated requests | Network timeouts, Gmail response caps, four concurrent metadata requests, retry backoff and local cache limits. |
| Medium | Unsigned distribution or update substitution | CI builds unsigned preview installers. No automatic updater or signing certificate is configured; do not claim verified updates. |
| Low | Repudiation and incident diagnostics | No sensitive request logging is added. There is no central audit log or crash-report service. |

## Migration and recovery

On first open, a plaintext SQLite database is checkpointed, exported to a new SQLCipher database, integrity-checked, and swapped into place. A failed swap attempts to restore the original; startup recovery handles a preserved migration backup. Old plaintext files are removed after success. File deletion and SSD wear leveling cannot guarantee forensic erasure. If the OS credential entry containing the database key is lost, the encrypted database cannot be recovered by MailSpace.

## Remaining release gates

Google consent and scope verification, actual authorized-account testing, code signing, signed update infrastructure, external security review, Windows Hello support and local-network IMAP opt-in remain outside the current tested implementation. Security & Privacy settings report unsigned updates as unconfigured.
