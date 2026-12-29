# Google OAuth setup for MailSpace

1. In Google Cloud Console, select the MailSpace project and enable the Gmail API.
2. Configure Google Auth Platform consent and add `https://www.googleapis.com/auth/gmail.readonly`, `openid`, and `email`. In Testing mode, add each intended test account to the test-user list. Google Workspace administrators may impose additional restrictions.
3. Create an OAuth client with application type **Desktop app**. Download its JSON. A `web` JSON is not suitable for MailSpace's random loopback callback.
4. Run `powershell -File scripts/configure-google-client.ps1 -InputPath "C:\path\to\desktop-client.json"` from the repository root. The script validates the `installed` section and writes only the public Client ID to `src-tauri/google-client-id.txt`. It does not copy `client_secret`.
5. Build with `pnpm tauri build` or use the CI workflow. `MAILSPACE_GOOGLE_CLIENT_ID` can override the bundled ID for a separate testing build.
6. In the app, choose **Sign in with Google**. The system browser opens Google's screen and returns to a temporary `127.0.0.1` callback. Verify the selected account, then sync. The app never asks for a Google password.

The code uses Authorization Code + PKCE S256, state, an OpenID Connect nonce, locally verified Google ID-token signature, audience and issuer checks, and exact account matching when an email is entered. Refresh tokens remain in the system credential store. Each account gets its own credential entry.

The Gmail API adapter uses `gmail.readonly` for message lists, labels, metadata, raw MIME, attachments, search, and History API changes. This scope cannot modify read/star flags, so those actions are disabled for Gmail accounts. Experimental Google IMAP accounts from earlier development branches must be removed and added again; their old full-scope grant should be revoked in Google Account settings. Other IMAP providers are unaffected.

Before public release, complete any Google verification and security assessment required for the chosen scopes and audience. The client ID alone does not grant production access. See [Google's desktop OAuth guide](https://developers.google.com/identity/protocols/oauth2/native-app), [Gmail scope reference](https://developers.google.com/workspace/gmail/api/auth/scopes), and [restricted-scope verification](https://developers.google.com/identity/protocols/oauth2/production-readiness/restricted-scope-verification).
