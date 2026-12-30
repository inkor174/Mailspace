import { useEffect, useState } from 'react';
import { useMutation } from '@tanstack/react-query';
import { Button, Checkbox, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, Field, Input, Select } from '@fluentui/react-components';
import { api, accountInputSchema } from '../lib/api';
import { emailDomain, knownProvider, lookupProvider, resolveLoginUsername, updateProviderInBackground, type ProviderMatch } from '../lib/providers';

const displayName = (email: string) => email.split('@')[0].split('+')[0].replace(/[._-]+/g, ' ').trim() || email;
const emptySettings: ProviderMatch = { name: 'Custom provider', host: '', port: 993, encryption: 'tls', usernamePattern: '%EMAILADDRESS%', authMethods: ['password-cleartext'], source: 'manual', requiresConfirmation: true };

export function AddAccount({ open, close, added }: { open: boolean; close: () => void; added: (id: string) => void }) {
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [detected, setDetected] = useState<{ email: string; settings: ProviderMatch } | null>(null);
  const [manual, setManual] = useState<ProviderMatch | null>(null);
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [confirmed, setConfirmed] = useState(false);
  const [discovery, setDiscovery] = useState<'idle' | 'looking' | 'found' | 'missing'>('idle');
  const [error, setError] = useState('');
  const [googleAvailable, setGoogleAvailable] = useState(false);
  const isGmail = ['gmail.com', 'googlemail.com'].includes(emailDomain(email) ?? '');
  useEffect(() => {
    if (open) void api.googleOAuthAvailable().then(setGoogleAvailable).catch(() => setGoogleAvailable(false));
  }, [open]);
  const current = manual ?? (detected?.email === email ? detected.settings : null) ?? knownProvider(email);
  const reset = () => { setEmail(''); setPassword(''); setDetected(null); setManual(null); setAdvancedOpen(false); setConfirmed(false); setDiscovery('idle'); setError(''); close(); };

  useEffect(() => {
    if (!open || !emailDomain(email) || knownProvider(email)) return;
    const controller = new AbortController();
    const currentEmail = email;
    const timer = window.setTimeout(async () => {
      try {
        const settings = await lookupProvider(currentEmail, controller.signal);
        if (controller.signal.aborted) return;
        setDetected(settings ? { email: currentEmail, settings } : null);
        setDiscovery(settings ? 'found' : 'missing');
      } catch {
        if (!controller.signal.aborted) setDiscovery('missing');
      }
    }, 350);
    return () => { window.clearTimeout(timer); controller.abort(); };
  }, [open, email]);

  const mutation = useMutation({
    mutationFn: async () => {
      const login = email.trim();
      if (!emailDomain(login)) throw new Error('Enter a valid email address.');
      if (!password) throw new Error('Enter your password or app password.');
      let settings = current;
      if (!settings) {
        try { settings = await lookupProvider(login); }
        catch { throw new Error('Could not look up IMAP settings. Check your connection or open Advanced settings.'); }
      }
      if (!settings) throw new Error('No IMAP settings were found. Open Advanced settings to enter your provider’s server.');
      if (settings.requiresConfirmation && !confirmed) {
        setAdvancedOpen(true);
        throw new Error('Review the detected server and confirm it before sending your password.');
      }
      if (settings.requiresOAuth) throw new Error('This provider requires OAuth2. MailSpace currently supports Google OAuth; other providers need a registered app.');
      const loginUsername = resolveLoginUsername(settings.usernamePattern, login);
      if (!loginUsername) throw new Error('Check the IMAP login name in Advanced settings.');
      const parsed = accountInputSchema.safeParse({
        email: login, loginUsername, password, name: displayName(login),
        host: settings.host, port: settings.port, encryption: settings.encryption,
      });
      if (!parsed.success) throw new Error('Check the email, password, server, port, and login name.');
      return api.addAccount(parsed.data);
    },
    onSuccess: account => { reset(); added(account.id); },
    onError: e => {
      const message = e instanceof Error ? e.message : String(e);
      setError(isGmail && message.startsWith('Authentication failed')
        ? 'Gmail rejected the sign-in. Use Sign in with Google or a Google app password.'
        : message);
    },
  });
  const googleMutation = useMutation({
    mutationFn: () => api.addGoogleAccount(emailDomain(email) ? email.trim() : undefined),
    onSuccess: account => { reset(); added(account.id); },
    onError: e => setError(e instanceof Error ? e.message : String(e)),
  });

  const changeEmail = (next: string) => {
    const settings = knownProvider(next);
    if (settings) void updateProviderInBackground(next);
    setEmail(next); setDetected(settings ? { email: next, settings } : null); setManual(null);
    setConfirmed(false); setError('');
    setDiscovery(settings ? 'found' : emailDomain(next) ? 'looking' : 'idle');
  };
  const updateManual = (patch: Partial<ProviderMatch>) => {
    setManual({ ...(current ?? emptySettings), ...patch, source: 'manual', requiresConfirmation: true });
    setConfirmed(false); setError('');
  };
  const shown = current ?? emptySettings;

  return <Dialog open={open} onOpenChange={(_, data) => { if (!data.open) reset(); }}>
    <DialogSurface className="account-dialog"><DialogBody>
      <DialogTitle>Add an account</DialogTitle>
      <DialogContent className="form-grid">
        <p className="muted">Enter your email and password. MailSpace finds the IMAP settings automatically.</p>
        <Field label="Email address" required><Input value={email} onChange={(_, data) => changeEmail(data.value)} type="email" autoComplete="email" placeholder="name@example.com" /></Field>
        {discovery !== 'idle' && <p className="provider-status" role="status">{discovery === 'looking' ? 'Finding mail settings…' : current ? `${current.name} · ${current.source}` : 'No settings found. Open Advanced settings.'}</p>}
        <Field label="Password or app password" required><Input value={password} onChange={(_, data) => { setPassword(data.value); setError(''); }} type="password" autoComplete="new-password" /></Field>
        {isGmail && <p className="muted">{googleAvailable ? 'Use Sign in with Google, or enter a Google app password.' : 'Use a Google app password. Google sign-in requires an OAuth client ID in this build.'}</p>}
        <details className="advanced-settings" open={advancedOpen} onToggle={event => setAdvancedOpen(event.currentTarget.open)}>
          <summary>Advanced settings and diagnostics</summary>
          <p>Source: {shown.source}. Authentication: {shown.authMethods.join(', ') || 'not specified'}.</p>
          <Field label="IMAP server"><Input value={shown.host} onChange={(_, data) => updateManual({ host: data.value.toLowerCase() })} placeholder="imap.example.com" /></Field>
          <div className="form-row"><Field label="Port"><Input type="number" value={String(shown.port)} onChange={(_, data) => updateManual({ port: Number(data.value) })} /></Field>
            <Field label="Security"><Select value={shown.encryption} onChange={event => updateManual({ encryption: event.target.value as ProviderMatch['encryption'] })}><option value="tls">SSL/TLS</option><option value="starttls">STARTTLS</option></Select></Field></div>
          <Field label="IMAP login name"><Input value={shown.usernamePattern} onChange={(_, data) => updateManual({ usernamePattern: data.value })} /></Field>
          {shown.requiresConfirmation && <Checkbox label={`I verified that ${shown.host || 'this server'} belongs to my email provider.`} checked={confirmed} onChange={(_, data) => setConfirmed(!!data.checked)} />}
        </details>
        {error && <p className="error" role="alert">{error}</p>}
      </DialogContent>
      <DialogActions><Button onClick={reset}>Cancel</Button>{googleAvailable && <Button disabled={mutation.isPending || googleMutation.isPending} onClick={() => googleMutation.mutate()}>{googleMutation.isPending ? 'Waiting for Google…' : 'Sign in with Google'}</Button>}<Button appearance="primary" disabled={mutation.isPending || googleMutation.isPending} onClick={() => mutation.mutate()}>{mutation.isPending ? 'Connecting…' : 'Connect with password'}</Button></DialogActions>
    </DialogBody></DialogSurface>
  </Dialog>;
}
