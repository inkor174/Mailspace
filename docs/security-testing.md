# Security testing guide

## Automated

Run `pnpm test`, `pnpm build`, and `cargo test -p mailspace-core`. GitHub CI also builds an NSIS Windows installer. Tests use synthetic messages, domains, keys and OAuth requests; they do not include real mailbox credentials.

## Manual checks with an account you control

1. Create a test Google account or add your own account to the Google Auth Platform test-user list. Confirm the Gmail API is enabled.
2. Sign in through the system browser. Confirm MailSpace never asks for a Google password and rejects a different selected account when an email was entered.
3. Sync Gmail, inspect inbox and other labels, search for a known message, open HTML and plain-text mail, and save a test attachment. Confirm read/star controls are disabled for Gmail.
4. Disconnect the network and reopen a message whose body was previously cached. Disable body caching and confirm offline content is removed.
5. Test a non-Gmail IMAP account over TLS and STARTTLS, including an app password where required. Confirm a bad certificate is rejected.
6. Upgrade from an older plaintext MailSpace database using a disposable test profile. Check the `mailspace.db` header is no longer `SQLite format 3`, existing accounts and listings remain, and the key is in the OS credential store.
7. Test a synthetic HTML message with remote images, `javascript:` links, CSS imports, frames and tracking pixels. None should load; external links must show their real domain before opening.
8. Revoke a test Google account in Security & Privacy. Confirm its local credential and data are removed and Google reports the grant revoked.

Do not use a list of third-party mailbox credentials for testing. A successful CI build does not prove Google consent, live mailbox access, Authenticode signing or Google verification.
