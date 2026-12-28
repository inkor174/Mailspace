# Mail server discovery

MailSpace keeps account setup to an email address and a password or app password. Advanced settings expose the selected IMAP host, port, TLS mode, username template, authentication methods, and source. Google OAuth uses a separate button in builds configured with a Google Desktop OAuth Client ID.

## Sources and order

The client uses a curated set of common providers and a bundled snapshot of Thunderbird ISPDB (115 IMAP configurations and 816 domain aliases at revision `713ec7c20488`). A custom configuration takes precedence. For domains outside the local data, the Rust `MailServerDiscovery` checks provider HTTPS autoconfig, Microsoft HTTPS Autodiscover, Thunderbird's HTTPS ISPDB endpoint, DNS SRV, DNS MX hints, and standard IMAP hostnames. MX is only a provider hint; an MX host is never treated as the IMAP host. DNS and hostname probes require explicit confirmation before a password is sent.

The snapshot can be regenerated with `scripts/update-ispdb.ps1` from Thunderbird's public `autoconfig` repository. The snapshot's source and MPL 2.0 notice are under `third_party/thunderbird-ispdb/`. Bundled data changes when a new app version is built. For domains encountered by the desktop app, background HTTPS checks cache newer provider data for 24 hours; failures back off from 15 minutes up to six hours. A domain can also be updated from Settings > Mail providers. The app works with bundled data when the network is unavailable.

Only the domain is sent to discovery services. Passwords and tokens are never included in discovery requests or exported provider settings. HTTPS requests reject redirects, cap XML responses, prohibit DTDs, and connect only to public IP addresses. IMAP requires validated TLS, including after STARTTLS. A server found from untrusted DNS or manual settings needs user confirmation.

Discovery does not prove that an account permits IMAP or that its password is valid. OAuth2-only providers need their own registered OAuth application; this branch implements the Google flow only. Google sign-in needs `MAILSPACE_GOOGLE_CLIENT_ID` in the build environment and the matching Google OAuth consent configuration. Without it, the Google button is hidden and Gmail can still use an app password where the Google account supports one.

## Limitations

- Provider data cannot cover every domain. Some providers disable IMAP or require an unavailable authentication method.
- The bundled snapshot is updated with a new app build; runtime refresh updates cached configurations for encountered domains, not the bundled file.
- Changing the address cancels the previous desktop discovery request. Individual connection and synchronization operations have their own network timeouts but are not yet user-cancellable.
- Live sign-in has not been verified against a real mailbox in automated tests. No user credentials are included in tests.
