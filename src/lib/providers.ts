import snapshot from './ispdb-snapshot.json';

export type ImapSettings = { host: string; port: number; encryption: 'tls' | 'starttls' };
export type ProviderMatch = ImapSettings & {
  name: string;
  source: string;
  usernamePattern: string;
  authMethods: string[];
  requiresOAuth?: boolean;
  unsupportedLogin?: boolean;
  requiresConfirmation?: boolean;
};

type SnapshotServer = { host: string; port: number; encryption: 'tls' | 'starttls'; username: string; authentication: string[] };
type SnapshotProvider = { name: string; domains: string[]; servers: SnapshotServer[]; sourceFile: string };
const snapshotByDomain = new Map<string, SnapshotProvider>();
for (const provider of snapshot.providers as SnapshotProvider[]) {
  for (const domain of provider.domains) if (!snapshotByDomain.has(domain)) snapshotByDomain.set(domain, provider);
}
export const ispdbInfo = { version: snapshot.version, updatedAt: snapshot.updatedAt, domainCount: snapshot.domainCount, providerCount: snapshot.providerCount };

export function resolveLoginUsername(pattern: string, email: string): string | null {
  const domain = emailDomain(email);
  if (!domain) return null;
  const localPart = email.trim().split('@')[0];
  const resolved = (pattern || '%EMAILADDRESS%')
    .replaceAll('%EMAILADDRESS%', email.trim())
    .replaceAll('%EMAILLOCALPART%', localPart)
    .replaceAll('%EMAILDOMAIN%', domain);
  return resolved && !resolved.includes('%') && !/[\r\n\x00-\x1f]/.test(resolved) ? resolved : null;
}

const validHost = (host: string) => /^[a-z0-9-]+(?:\.[a-z0-9-]+)+$/.test(host);

const groups: Array<[string, string, string[]]> = [
  ['Google', 'imap.gmail.com', ['gmail.com', 'googlemail.com']],
  ['Microsoft', 'outlook.office365.com', ['outlook.com', 'hotmail.com', 'live.com', 'msn.com', 'outlook.ru', 'hotmail.co.uk']],
  ['Yahoo', 'imap.mail.yahoo.com', ['yahoo.com', 'yahoo.co.uk', 'yahoo.fr', 'yahoo.de', 'yahoo.ca', 'yahoo.com.au', 'ymail.com', 'rocketmail.com']],
  ['Apple iCloud', 'imap.mail.me.com', ['icloud.com', 'me.com', 'mac.com']],
  ['Yandex Mail', 'imap.yandex.ru', ['yandex.ru', 'yandex.com', 'yandex.kz', 'yandex.by', 'ya.ru']],
  ['Mail.ru', 'imap.mail.ru', ['mail.ru', 'inbox.ru', 'list.ru', 'bk.ru', 'internet.ru']],
  ['Rambler', 'imap.rambler.ru', ['rambler.ru', 'lenta.ru', 'autorambler.ru', 'ro.ru', 'myrambler.ru']],
  ['AOL', 'imap.aol.com', ['aol.com', 'aim.com']],
  ['GMX', 'imap.gmx.net', ['gmx.com', 'gmx.net', 'gmx.de', 'gmx.at', 'gmx.ch']],
  ['WEB.DE', 'imap.web.de', ['web.de']],
  ['Fastmail', 'imap.fastmail.com', ['fastmail.com', 'fastmail.fm']],
  ['Firstmail', 'imap.firstmail.ltd', ['durovmail.com', 'firstmailprime.com', 'fmze.net', 'otpzmail.com']],
];

const known = new Map<string, ProviderMatch>();
for (const [name, host, domains] of groups) {
  for (const domain of domains) known.set(domain, {
    name, host, port: 993, encryption: 'tls', source: 'local', usernamePattern: '%EMAILADDRESS%',
    authMethods: name === 'Microsoft' ? ['oauth2'] : name === 'Google' ? ['oauth2', 'password-cleartext'] : ['password-cleartext'],
    requiresOAuth: name === 'Microsoft',
  });
}

export function emailDomain(email: string): string | null {
  const domain = email.trim().toLowerCase().match(/^[^\s@]+@([a-z0-9-]+(?:\.[a-z0-9-]+)+)$/i)?.[1];
  return domain ?? null;
}

export function knownProvider(email: string): ProviderMatch | null {
  const domain = emailDomain(email);
  if (!domain) return null;
  const curated = known.get(domain);
  if (curated) return curated;
  const provider = snapshotByDomain.get(domain);
  if (!provider) return null;
  const candidates = provider.servers.map(server => {
    const host = server.host.replaceAll('%EMAILDOMAIN%', domain).replaceAll('%EMAILADDRESS%', email.trim().toLowerCase());
    const authMethods = server.authentication;
    if (!validHost(host) || server.port < 1 || server.port > 65535) return null;
    return {
      name: provider.name, host, port: server.port, encryption: server.encryption,
      source: 'ispdb-local' as const, usernamePattern: server.username || '%EMAILADDRESS%', authMethods,
      requiresOAuth: authMethods.length > 0 && authMethods.every(method => method === 'oauth2'),
      unsupportedLogin: !resolveLoginUsername(server.username, email),
    };
  }).filter((candidate): candidate is NonNullable<typeof candidate> => candidate !== null);
  return candidates.find(candidate => candidate.encryption === 'tls' && !candidate.unsupportedLogin)
    ?? candidates.find(candidate => !candidate.unsupportedLogin) ?? candidates[0] ?? null;
}

export function providerSettings(email: string): ImapSettings | null {
  const match = knownProvider(email);
  return match ? { host: match.host, port: match.port, encryption: match.encryption } : null;
}

export async function lookupProvider(email: string, signal?: AbortSignal): Promise<ProviderMatch | null> {
  const local = knownProvider(email);
  if (local) return local;
  const domain = emailDomain(email);
  if (!domain) return null;
  if (typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window) {
    const { invoke } = await import('@tauri-apps/api/core');
    const result = await invoke<{
      name: string; host: string; port: number; encryption: 'tls' | 'starttls';
      usernamePattern: string; authMethods: string[]; source: string; requiresConfirmation: boolean;
    } | null>('discover_provider', { email });
    if (signal?.aborted) throw new DOMException('Discovery cancelled', 'AbortError');
    return result ? {
      ...result, requiresOAuth: result.authMethods.length > 0 && result.authMethods.every(method => method === 'oauth2'),
      unsupportedLogin: !resolveLoginUsername(result.usernamePattern, email),
    } : null;
  }
  const response = await fetch(`https://autoconfig.thunderbird.net/v1.1/${encodeURIComponent(domain)}`, {
    signal, credentials: 'omit', headers: { Accept: 'application/xml, text/xml' },
  });
  if (!response.ok) return null;
  const document = new DOMParser().parseFromString(await response.text(), 'application/xml');
  if (document.querySelector('parsererror')) return null;
  const servers = Array.from(document.querySelectorAll('incomingServer[type="imap"]'));
  const candidates = servers.map(server => {
    const host = server.querySelector('hostname')?.textContent?.trim().toLowerCase() ?? '';
    const port = Number(server.querySelector('port')?.textContent?.trim());
    const socketType = server.querySelector('socketType')?.textContent?.trim().toUpperCase();
    const encryption: ImapSettings['encryption'] | null = socketType === 'SSL' ? 'tls' : socketType === 'STARTTLS' ? 'starttls' : null;
    const username = server.querySelector('username')?.textContent?.trim() ?? '%EMAILADDRESS%';
    const authentications = Array.from(server.querySelectorAll('authentication')).map(item => item.textContent?.trim().toLowerCase());
    if (!validHost(host) || !Number.isInteger(port) || port < 1 || port > 65535 || !encryption) return null;
    return {
      name: (() => { const label = document.querySelector('displayShortName')?.textContent?.trim() || domain; return /^[\x20-\x7e]+$/.test(label) ? label : domain; })(),
      host, port, encryption, source: 'thunderbird' as const, usernamePattern: username, authMethods: authentications.filter((item): item is string => !!item),
      requiresOAuth: authentications.length > 0 && authentications.every(item => item === 'oauth2'),
      unsupportedLogin: !resolveLoginUsername(username, email),
    };
  }).filter((item): item is NonNullable<typeof item> => item !== null);
  return candidates.find(item => item.encryption === 'tls' && !item.unsupportedLogin)
    ?? candidates.find(item => !item.unsupportedLogin)
    ?? candidates[0]
    ?? null;
}
