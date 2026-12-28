import { useState } from 'react';
import { Button, Field, Input, Select } from '@fluentui/react-components';
import { clearProviderCache, customProviders, deleteCustomProvider, ispdbInfo, knownProvider, lookupProvider, refreshProvider, saveCustomProvider, type ProviderMatch } from '../lib/providers';

const defaultConfig = (domain: string): ProviderMatch => ({ name: domain || 'Custom provider', host: '', port: 993, encryption: 'tls', usernamePattern: '%EMAILADDRESS%', authMethods: ['password-cleartext'], source: 'custom', requiresConfirmation: true });

export function ProviderSettings() {
  const [domain, setDomain] = useState('');
  const [result, setResult] = useState<ProviderMatch | null>(null);
  const [draft, setDraft] = useState<ProviderMatch | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const [revision, setRevision] = useState(0);
  const cleanDomain = domain.trim().toLowerCase();
  const searchEmail = `config@${cleanDomain}`;

  const run = async (update: boolean) => {
    setBusy(true); setMessage('');
    try {
      const match = update ? await refreshProvider(searchEmail) : knownProvider(searchEmail) ?? await lookupProvider(searchEmail);
      setResult(match); setDraft(match ? { ...match, source: 'custom', requiresConfirmation: true } : defaultConfig(cleanDomain));
      setMessage(match ? `${match.name} found via ${match.source}.` : 'No IMAP configuration found for this domain.');
    } catch (error) { setMessage(error instanceof Error ? error.message : String(error)); }
    finally { setBusy(false); }
  };

  const save = () => {
    try {
      saveCustomProvider(cleanDomain, draft ?? defaultConfig(cleanDomain));
      setRevision(revision + 1); setMessage('Custom configuration saved. Review the server before entering a password.');
    } catch (error) { setMessage(error instanceof Error ? error.message : String(error)); }
  };
  const remove = () => { deleteCustomProvider(cleanDomain); setRevision(revision + 1); setMessage('Custom configuration removed.'); };
  const exportSettings = () => {
    const blob = new Blob([JSON.stringify(customProviders(), null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a'); link.href = url; link.download = 'mailspace-provider-settings.json'; link.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  };
  const importSettings = async (file?: File) => {
    if (!file) return;
    try {
      if (file.size > 256_000) throw new Error('The provider settings file is too large.');
      const parsed = JSON.parse(await file.text());
      if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) throw new Error('Invalid provider settings file.');
      let count = 0;
      for (const [name, config] of Object.entries(parsed)) {
        saveCustomProvider(name, config as ProviderMatch);
        count++;
      }
      setRevision(revision + 1); setMessage(`Imported ${count} provider configurations. No credentials were imported.`);
    } catch (error) { setMessage(error instanceof Error ? error.message : String(error)); }
  };
  const updateDraft = (patch: Partial<ProviderMatch>) => setDraft(current => ({ ...(current ?? defaultConfig(cleanDomain)), ...patch }));
  const customCount = Object.keys(customProviders()).length;

  return <section className="provider-settings">
    <h3>Mail providers</h3>
    <p>Bundled Thunderbird ISPDB: {ispdbInfo.providerCount} configurations, {ispdbInfo.domainCount} domains. Revision {ispdbInfo.version.slice(0, 12)} · {new Date(ispdbInfo.updatedAt).toLocaleDateString('en-US')}. Custom configurations: {customCount}.</p>
    <Field label="Find a domain"><Input value={domain} onChange={(_, data) => { setDomain(data.value); setResult(null); setDraft(null); setMessage(''); }} placeholder="example.com" /></Field>
    <div className="provider-actions"><Button disabled={busy || !cleanDomain} onClick={() => void run(false)}>Find</Button><Button disabled={busy || !cleanDomain} onClick={() => void run(true)}>{busy ? 'Checking…' : 'Update this domain'}</Button><Button disabled={busy} onClick={() => void clearProviderCache().then(() => setMessage('Discovery cache cleared.'))}>Reset cache</Button></div>
    {message && <p role="status">{message}</p>}
    {result && <p>IMAP: {result.host}:{result.port} · {result.encryption.toUpperCase()} · Login: {result.usernamePattern} · Auth: {result.authMethods.join(', ') || 'unspecified'}.</p>}
    {draft && <div className="provider-editor">
      <Field label="Provider name"><Input value={draft.name} onChange={(_, data) => updateDraft({ name: data.value })} /></Field>
      <Field label="IMAP server"><Input value={draft.host} onChange={(_, data) => updateDraft({ host: data.value.toLowerCase() })} /></Field>
      <div className="form-row"><Field label="Port"><Input type="number" value={String(draft.port)} onChange={(_, data) => updateDraft({ port: Number(data.value) })} /></Field>
        <Field label="Security"><Select value={draft.encryption} onChange={event => updateDraft({ encryption: event.target.value as ProviderMatch['encryption'] })}><option value="tls">SSL/TLS</option><option value="starttls">STARTTLS</option></Select></Field></div>
      <Field label="IMAP login format"><Input value={draft.usernamePattern} onChange={(_, data) => updateDraft({ usernamePattern: data.value })} /></Field>
      <div className="provider-actions"><Button onClick={save}>Save custom configuration</Button>{customProviders()[cleanDomain] && <Button onClick={remove}>Remove custom</Button>}</div>
    </div>}
    <div className="provider-actions"><Button onClick={exportSettings}>Export custom settings</Button><label className="provider-import">Import custom settings<input type="file" accept="application/json,.json" onChange={event => void importSettings(event.target.files?.[0])} /></label></div>
  </section>;
}
