import { useEffect, useState } from 'react';
import { useMutation } from '@tanstack/react-query';
import { Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, Field, Input } from '@fluentui/react-components';
import { api, accountInputSchema } from '../lib/api';
import { emailDomain, knownProvider, lookupProvider, resolveLoginUsername, type ProviderMatch } from '../lib/providers';

const displayName = (email: string) => email.split('@')[0].split('+')[0].replace(/[._-]+/g, ' ').trim() || email;

export function AddAccount({ open, close, added }: { open: boolean; close: () => void; added: (id: string) => void }) {
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [detected, setDetected] = useState<{ email: string; settings: ProviderMatch } | null>(null);
  const [error, setError] = useState('');
  const isGmail = ['gmail.com', 'googlemail.com'].includes(emailDomain(email) ?? '');
  const reset = () => { setEmail(''); setPassword(''); setDetected(null); setError(''); close(); };

  useEffect(() => {
    if (!open || !emailDomain(email) || knownProvider(email)) return;
    const controller = new AbortController();
    const currentEmail = email;
    const timer = window.setTimeout(async () => {
      try {
        const settings = await lookupProvider(currentEmail, controller.signal);
        if (!controller.signal.aborted && settings) setDetected({ email: currentEmail, settings });
      } catch { /* The Connect action will retry and report lookup failures. */ }
    }, 350);
    return () => { window.clearTimeout(timer); controller.abort(); };
  }, [open, email]);

  const mutation = useMutation({
    mutationFn: async () => {
      const login = email.trim();
      if (!emailDomain(login)) throw new Error('Enter a valid email address.');
      if (!password) throw new Error('Enter your password or app password.');
      let settings = knownProvider(login) ?? (detected?.email === login ? detected.settings : null);
      if (!settings) {
        try { settings = await lookupProvider(login); }
        catch { throw new Error('Could not look up IMAP settings. Check your connection and try again.'); }
      }
      if (!settings) throw new Error('IMAP settings were not found for this email domain.');
      if (settings.unsupportedLogin) throw new Error('This provider requires a different IMAP login name, which MailSpace does not support yet.');
      if (settings.requiresOAuth) throw new Error('This provider requires OAuth2 sign-in, which MailSpace does not support yet.');
      const loginUsername = resolveLoginUsername(settings.usernamePattern, login);
      if (!loginUsername) throw new Error('The provider uses an unsupported IMAP login format.');
      const parsed = accountInputSchema.safeParse({
        email: login, loginUsername, password, name: displayName(login),
        host: settings.host, port: settings.port, encryption: settings.encryption,
      });
      if (!parsed.success) throw new Error('Enter a valid email address and password.');
      return api.addAccount(parsed.data);
    },
    onSuccess: account => { reset(); added(account.id); },
    onError: e => {
      const message = e instanceof Error ? e.message : String(e);
      setError(isGmail && message.startsWith('Authentication failed')
        ? 'Gmail rejected the sign-in. Use a Google app password if your account supports one; your usual Google password will not work here.'
        : message);
    },
  });
  const googleMutation = useMutation({
    mutationFn: api.addGoogleAccount,
    onSuccess: account => { reset(); added(account.id); },
    onError: e => setError(e instanceof Error ? e.message : String(e)),
  });

  const changeEmail = (next: string) => {
    setEmail(next);
    setDetected(null);
    setError('');
  };

  return <Dialog open={open} onOpenChange={(_, data) => { if (!data.open) reset(); }}>
    <DialogSurface className="account-dialog"><DialogBody>
      <DialogTitle>Add an account</DialogTitle>
      <DialogContent className="form-grid">
        <p className="muted">Enter your email and password. MailSpace detects the IMAP settings automatically.</p>
        <Field label="Email address" required><Input value={email} onChange={(_, data) => changeEmail(data.value)} type="email" autoComplete="email" placeholder="name@example.com" /></Field>
        <Field label="Password or app password" required><Input value={password} onChange={(_, data) => { setPassword(data.value); setError(''); }} type="password" autoComplete="new-password" /></Field>
        {isGmail && <p className="muted">Use Sign in with Google, or enter a Google app password below.</p>}
        {error && <p className="error" role="alert">{error}</p>}
      </DialogContent>
      <DialogActions><Button onClick={reset}>Cancel</Button><Button disabled={mutation.isPending || googleMutation.isPending} onClick={() => googleMutation.mutate()}>{googleMutation.isPending ? 'Waiting for Google…' : 'Sign in with Google'}</Button><Button appearance="primary" disabled={mutation.isPending || googleMutation.isPending} onClick={() => mutation.mutate()}>{mutation.isPending ? 'Connecting…' : 'Connect with password'}</Button></DialogActions>
    </DialogBody></DialogSurface>
  </Dialog>;
}
