import { useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Button, Field, Select, Switch } from '@fluentui/react-components';
import { api, isDesktop } from '../lib/api';

export function SecurityPrivacyCenter() {
  const queryClient = useQueryClient();
  const status = useQuery({ queryKey: ['security-status'], queryFn: api.securityStatus, enabled: isDesktop });
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const run = async (action: () => Promise<unknown>, success: string) => {
    setBusy(true); setMessage('');
    try {
      await action();
      await Promise.all(['security-status', 'accounts', 'messages', 'gmail-labels'].map(key => queryClient.invalidateQueries({ queryKey: [key] })));
      setMessage(success);
    } catch (error) { setMessage(error instanceof Error ? error.message : String(error)); }
    finally { setBusy(false); }
  };
  const current = status.data;
  return <section className="security-center">
    <h3>Security &amp; Privacy</h3>
    {!isDesktop && <p>Security status is available in the desktop app.</p>}
    {status.isError && <p role="alert">Could not read the security status.</p>}
    {current && <>
      <p>Local database: {current.databaseEncrypted ? 'encrypted with SQLCipher' : 'not encrypted'}. Credentials: {current.credentialStore}.</p>
      <p>Gmail permission: read-only. Remote images in mail: blocked. Telemetry: {current.telemetryEnabled ? 'enabled' : 'off'}. Automatic signed updates: {current.updateSignatureVerified ? 'verified' : 'not configured'}. Version {current.appVersion}.</p>
      <Switch label="Save message contents for offline reading" checked={current.contentCacheEnabled} disabled={busy} onChange={(_, data) => void run(() => api.setCachePolicy(data.checked, current.retentionDays), data.checked ? 'Encrypted offline cache enabled.' : 'Offline message content removed.')} />
      <Field label="Keep cached message contents"><Select value={String(current.retentionDays)} disabled={busy || !current.contentCacheEnabled} onChange={event => void run(() => api.setCachePolicy(true, Number(event.target.value)), 'Cache retention updated.')}><option value="7">7 days</option><option value="30">30 days</option><option value="90">90 days</option><option value="365">1 year</option></Select></Field>
      <Button disabled={busy} onClick={() => void run(() => api.clearContentCache(), 'Cached message contents cleared.')}>Clear all cached contents</Button>
      <h4>Accounts</h4>
      {current.accounts.map(account => <div className="security-account" key={account.id}>
        <span><strong>{account.email}</strong><small>{account.method}</small></span>
        <Button size="small" disabled={busy} onClick={() => void run(() => api.clearContentCache(account.id), `Cached content cleared for ${account.email}.`)}>Clear cache</Button>
        {account.method === 'Google OAuth2' && <Button size="small" disabled={busy} onClick={() => void run(() => api.reconnectGoogleAccount(account.id), `${account.email} reauthorized.`)}>Reauthorize</Button>}
        {account.method === 'Google OAuth2' && <Button size="small" disabled={busy} onClick={() => { if (window.confirm(`Revoke Google access and remove ${account.email} and its local mail?`)) void run(() => api.revokeGoogleAccount(account.id, true), `${account.email} revoked and removed.`); }}>Revoke &amp; remove</Button>}
        {account.method !== 'Google OAuth2' && <Button size="small" disabled={busy} onClick={() => { if (window.confirm(`Remove ${account.email} and its local mail?`)) void run(() => api.deleteAccount(account.id, true), `${account.email} removed.`); }}>Remove local data</Button>}
      </div>)}
      <div className="provider-actions"><Button onClick={() => void run(() => api.openExternalUrl('https://github.com/inkor174/Mailspace/blob/main/PRIVACY.md'), 'Opened privacy policy in your browser.')}>Privacy policy</Button><Button onClick={() => void run(() => api.openExternalUrl('https://github.com/inkor174/Mailspace/security/advisories/new'), 'Opened security reporting in your browser.')}>Report a vulnerability</Button></div>
    </>}
    {message && <p role="status">{message}</p>}
  </section>;
}
