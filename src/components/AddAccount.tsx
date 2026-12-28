import { useEffect, useState } from 'react';
import { useMutation } from '@tanstack/react-query';
import { Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, Field, Input, Select } from '@fluentui/react-components';
import { api, accountInputSchema, type AccountInput } from '../lib/api';
import { emailDomain, knownProvider, lookupProvider, type ProviderMatch } from '../lib/providers';

const empty: AccountInput = { email: '', name: '', host: '', port: 993, encryption: 'tls', password: '' };
const serverFields = ({ host, port, encryption }: ProviderMatch) => ({ host, port, encryption });

export function AddAccount({ open, close, added }: { open: boolean; close: () => void; added: (id: string) => void }) {
  const [value, setValue] = useState<AccountInput>(empty);
  const [manual, setManual] = useState(false);
  const [provider, setProvider] = useState<ProviderMatch | null>(null);
  const [discovery, setDiscovery] = useState<'idle' | 'looking' | 'found' | 'missing'>('idle');
  const [error, setError] = useState('');
  const reset = () => { setValue(empty); setManual(false); setProvider(null); setDiscovery('idle'); setError(''); close(); };
  const mutation = useMutation({
    mutationFn: api.addAccount,
    onSuccess: account => { reset(); added(account.id); },
    onError: e => setError(e instanceof Error ? e.message : String(e)),
  });
  const update = (patch: Partial<AccountInput>) => setValue(current => ({ ...current, ...patch }));

  const emailChanged = (email: string) => {
    const match = knownProvider(email);
    setValue(current => ({ ...current, email, ...(!manual ? match ? serverFields(match) : { host: '', port: 993, encryption: 'tls' as const } : {}) }));
    setProvider(match);
    setDiscovery(match ? 'found' : emailDomain(email) ? manual ? 'missing' : 'looking' : 'idle');
  };

  useEffect(() => {
    if (!open || manual || !emailDomain(value.email) || knownProvider(value.email)) return;
    const controller = new AbortController();
    const email = value.email;
    const timer = window.setTimeout(async () => {
      try {
        const match = await lookupProvider(email, controller.signal);
        if (controller.signal.aborted) return;
        setProvider(match);
        setDiscovery(match ? 'found' : 'missing');
        if (match && !match.unsupportedLogin) setValue(current => current.email === email ? { ...current, ...serverFields(match) } : current);
      } catch {
        if (!controller.signal.aborted) setDiscovery('missing');
      }
    }, 350);
    return () => { window.clearTimeout(timer); controller.abort(); };
  }, [open, manual, value.email]);

  const submit = () => {
    const parsed = accountInputSchema.safeParse(value);
    if (!parsed.success) { setError('Check the email, name, IMAP server, port, and password.'); return; }
    setError('');
    mutation.mutate(parsed.data);
  };

  return <Dialog open={open} onOpenChange={(_, data) => { if (!data.open) reset(); }}>
    <DialogSurface className="account-dialog"><DialogBody>
      <DialogTitle>Add an account</DialogTitle>
      <DialogContent className="form-grid">
        <p className="muted">Enter an email address to fill in known IMAP settings instantly. For other domains, only the domain is sent to Thunderbird's provider database. Your password stays in the system credential store.</p>
        <Field label="Email address" required><Input value={value.email} onChange={(_, d) => emailChanged(d.value)} type="email" autoComplete="email" placeholder="name@example.com" /></Field>
        {discovery !== 'idle' && <div className={`provider-status ${discovery}`} role="status">
          {manual ? 'Using manual server settings.' : discovery === 'looking' ? 'Looking up IMAP settings…' : discovery === 'missing' ? 'No settings found. Enter the server manually.' : `Found: ${provider?.name} · ${provider?.source === 'local' ? 'built-in database' : 'Thunderbird database'}`}
          {manual && <Button size="small" appearance="subtle" onClick={() => { setManual(false); const match = knownProvider(value.email); if (match) { setProvider(match); update(serverFields(match)); } }}>Detect again</Button>}
        </div>}
        {provider?.requiresOAuth && <p className="provider-warning">This provider may require OAuth2. This MailSpace preview supports a password or app password only.</p>}
        {provider?.unsupportedLogin && <p className="provider-warning">This provider needs a different IMAP login name, which this preview does not support yet.</p>}
        <Field label="Account display name" required><Input value={value.name} onChange={(_, d) => update({ name: d.value })} placeholder="For example, Personal" /></Field>
        <Field label="Password or app password" required><Input value={value.password} onChange={(_, d) => update({ password: d.value })} type="password" autoComplete="new-password" /></Field>
        <div className="form-row">
          <Field label="IMAP server" required><Input value={value.host} onChange={(_, d) => { setManual(true); update({ host: d.value }); }} placeholder="imap.example.com" /></Field>
          <Field label="Port" required><Input type="number" value={String(value.port)} onChange={(_, d) => { setManual(true); update({ port: Number(d.value) }); }} /></Field>
        </div>
        <Field label="Connection security"><Select value={value.encryption} onChange={e => { setManual(true); update({ encryption: e.target.value as AccountInput['encryption'] }); }}><option value="tls">SSL/TLS</option><option value="starttls">STARTTLS</option></Select></Field>
        {error && <p className="error" role="alert">{error}</p>}
      </DialogContent>
      <DialogActions><Button onClick={reset}>Cancel</Button><Button appearance="primary" disabled={mutation.isPending || !!provider?.unsupportedLogin} onClick={submit}>{mutation.isPending ? 'Checking connection…' : 'Connect account'}</Button></DialogActions>
    </DialogBody></DialogSurface>
  </Dialog>;
}
