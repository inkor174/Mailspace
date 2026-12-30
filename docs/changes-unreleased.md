# Unreleased discovery branch

## Security & Authentication Update

- Configured a bundled public Google Desktop OAuth Client ID and a build-time Desktop client secret from GitHub Actions secrets. Google treats installed apps as public clients; PKCE protects authorization codes.
- Fixed Google token exchange and refresh requests to include the Desktop client secret, and reject sign-in when Gmail read access was not granted.
- Switched new Gmail connections to Gmail API `gmail.readonly` with PKCE, state, nonce and locally verified Google ID tokens.
- Added Gmail labels, search, metadata and raw MIME reading, History API sync, and per-account token refresh/revocation.
- Added SQLCipher storage, OS-protected database key, verified migration from plaintext SQLite and encrypted offline message cache with retention settings.
- Added Security & Privacy controls, bounded MIME parsing, blocked remote HTML content and confirmed external link opening.
- Added a threat model, privacy draft, security reporting and test guide. Public signing and Google verification remain release gates.

- Bundled Thunderbird ISPDB IMAP snapshot with domain aliases, username templates, authentication methods, MPL notice, and an update script.
- Added HTTPS Autoconfig, Microsoft Autodiscover, Thunderbird online lookup, DNS SRV, MX hints, TLS probes, caching, network limits, request cancellation, and safer host validation.
- Added automatic provider detection in account setup and advanced IMAP configuration with confirmation for untrusted servers.
- Added Mail providers settings for search, update, custom configurations, cache reset, and credential-free import/export.
- Added Google OAuth2 PKCE and IMAP XOAUTH2 foundation. The Google action is shown only in builds with a Desktop OAuth Client ID.
- Migrated existing account rows without changing their password authentication or login names.
- Classified common IMAP authentication failures (disabled IMAP, app password, OAuth requirement, provider limits) without displaying raw server responses.
