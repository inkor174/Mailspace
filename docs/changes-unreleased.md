# Unreleased discovery branch

- Bundled Thunderbird ISPDB IMAP snapshot with domain aliases, username templates, authentication methods, MPL notice, and an update script.
- Added HTTPS Autoconfig, Microsoft Autodiscover, Thunderbird online lookup, DNS SRV, MX hints, TLS probes, caching, network limits, request cancellation, and safer host validation.
- Added automatic provider detection in account setup and advanced IMAP configuration with confirmation for untrusted servers.
- Added Mail providers settings for search, update, custom configurations, cache reset, and credential-free import/export.
- Added Google OAuth2 PKCE and IMAP XOAUTH2 foundation. The Google action is shown only in builds with a Desktop OAuth Client ID.
- Migrated existing account rows without changing their password authentication or login names.
- Classified common IMAP authentication failures (disabled IMAP, app password, OAuth requirement, provider limits) without displaying raw server responses.
