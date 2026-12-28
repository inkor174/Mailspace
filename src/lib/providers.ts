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

const validHost = (host: string) => host.length <= 253 && host.includes('.') && host.split('.').every(label =>
  label.length > 0 && label.length <= 63 && /^[a-z0-9](?:[a-z0-9-]*[a-z0-9])?$/.test(label));
const CUSTOM_KEY = 'mailspace-custom-providers-v1';
const CACHE_KEY = 'mailspace-discovery-cache-v1';
const UPDATE_KEY = 'mailspace-provider-update-v1';
type Cached = { value: ProviderMatch | null; expires: number };

function readStorage<T>(key: string, fallback: T): T {
  try { return typeof localStorage === 'undefined' ? fallback : JSON.parse(localStorage.getItem(key) || 'null') || fallback; }
  catch { return fallback; }
}
function writeStorage(key: string, value: unknown) {
  try { if (typeof localStorage !== 'undefined') localStorage.setItem(key, JSON.stringify(value)); }
  catch { /* Mail setup still works without persistent cache. */ }
}
function validMatch(value: ProviderMatch | null): value is ProviderMatch {
  return !!value && validHost(value.host) && Number.isInteger(value.port) && value.port > 0 && value.port <= 65535
    && ['tls', 'starttls'].includes(value.encryption) && typeof value.usernamePattern === 'string'
    && Array.isArray(value.authMethods);
}
export function customProviders(): Record<string, ProviderMatch> {
  const values = readStorage<Record<string, ProviderMatch>>(CUSTOM_KEY, {});
  return Object.fromEntries(Object.entries(values).filter(([domain, value]) => validHost(domain) && validMatch(value))
    .map(([domain, value]) => [domain, {
      name: String(value.name || domain), host: value.host, port: value.port, encryption: value.encryption,
      usernamePattern: value.usernamePattern, authMethods: ['password-cleartext'], source: 'custom', requiresConfirmation: true,
    }]));
}
export function saveCustomProvider(domain: string, config: ProviderMatch) {
  domain = domain.trim().toLowerCase();
  if (!validHost(domain) || !validMatch(config)) throw new Error('Enter a valid domain, IMAP host, and port.');
  const values = customProviders();
  values[domain] = { name: config.name || domain, host: config.host, port: config.port, encryption: config.encryption,
    usernamePattern: config.usernamePattern, authMethods: ['password-cleartext'], source: 'custom', requiresConfirmation: true };
  writeStorage(CUSTOM_KEY, values);
}
export function deleteCustomProvider(domain: string) {
  const values = customProviders();
  delete values[domain.toLowerCase()];
  writeStorage(CUSTOM_KEY, values);
}
function cached(domain: string): Cached | null {
  const entry = readStorage<Record<string, Cached>>(CACHE_KEY, {})[domain];
  return entry && entry.expires > Date.now() && (!entry.value || validMatch(entry.value)) ? entry : null;
}
function remember(domain: string, value: ProviderMatch | null) {
  const entries = readStorage<Record<string, Cached>>(CACHE_KEY, {});
  entries[domain] = { value, expires: Date.now() + (value ? 24 * 3600_000 : 10 * 60_000) };
  writeStorage(CACHE_KEY, Object.fromEntries(Object.entries(entries).filter(([, entry]) => entry.expires > Date.now())));
}
export async function clearProviderCache() {
  try { localStorage.removeItem(CACHE_KEY); } catch { /* Ignore unavailable storage. */ }
  if (typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window) {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('clear_discovery_cache');
  }
}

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
  const custom = customProviders()[domain];
  if (custom) return custom;
  const stored = cached(domain);
  if (stored?.value) return stored.value;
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

async function fetchProvider(email: string, signal?: AbortSignal): Promise<ProviderMatch | null> {
  const domain = emailDomain(email);
  if (!domain) return null;
  if (typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window) {
    const { invoke } = await import('@tauri-apps/api/core');
    if (signal?.aborted) throw new DOMException('Discovery cancelled', 'AbortError');
    const requestId = crypto.randomUUID();
    const onAbort = () => { void invoke('cancel_discovery', { requestId }).catch(() => undefined); };
    signal?.addEventListener('abort', onAbort, { once: true });
    let result;
    try { result = await invoke<{
      name: string; host: string; port: number; encryption: 'tls' | 'starttls';
      usernamePattern: string; authMethods: string[]; source: string; requiresConfirmation: boolean;
    } | null>('discover_provider', { email, requestId }); }
    catch (error) {
      if (signal?.aborted) throw new DOMException('Discovery cancelled', 'AbortError');
      throw error;
    } finally { signal?.removeEventListener('abort', onAbort); }
    if (signal?.aborted) throw new DOMException('Discovery cancelled', 'AbortError');
    return result ? {
      ...result, requiresOAuth: !['gmail.com', 'googlemail.com'].includes(domain) && result.authMethods.length > 0 && result.authMethods.every(method => method === 'oauth2'),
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
    const host = (server.querySelector('hostname')?.textContent?.trim().toLowerCase() ?? '').replaceAll('%emaildomain%', domain);
    const port = Number(server.querySelector('port')?.textContent?.trim());
    const socketType = server.querySelector('socketType')?.textContent?.trim().toUpperCase();
    const encryption: ImapSettings['encryption'] | null = socketType === 'SSL' ? 'tls' : socketType === 'STARTTLS' ? 'starttls' : null;
    const username = server.querySelector('username')?.textContent?.trim() ?? '%EMAILADDRESS%';
    const authentications = Array.from(server.querySelectorAll('authentication')).map(item => item.textContent?.trim().toLowerCase());
    if (!validHost(host) || !Number.isInteger(port) || port < 1 || port > 65535 || !encryption) return null;
    return {
      name: (() => { const label = document.querySelector('displayShortName')?.textContent?.trim() || domain; return /^[\x20-\x7e]+$/.test(label) ? label : domain; })(),
      host, port, encryption, source: 'thunderbird' as const, usernamePattern: username, authMethods: authentications.filter((item): item is string => !!item),
      requiresOAuth: !['gmail.com', 'googlemail.com'].includes(domain) && authentications.length > 0 && authentications.every(item => item === 'oauth2'),
      unsupportedLogin: !resolveLoginUsername(username, email),
    };
  }).filter((item): item is NonNullable<typeof item> => item !== null);
  return candidates.find(item => item.encryption === 'tls' && !item.unsupportedLogin)
    ?? candidates.find(item => !item.unsupportedLogin)
    ?? candidates[0]
    ?? null;
}

export async function lookupProvider(email: string, signal?: AbortSignal): Promise<ProviderMatch | null> {
  if (signal?.aborted) throw new DOMException('Discovery cancelled', 'AbortError');
  const local = knownProvider(email);
  if (local) return local;
  const domain = emailDomain(email);
  if (!domain) return null;
  const stored = cached(domain);
  if (stored) return stored.value;
  const result = await fetchProvider(email, signal);
  if (!signal?.aborted) remember(domain, result);
  if (signal?.aborted) throw new DOMException('Discovery cancelled', 'AbortError');
  return result;
}

export async function refreshProvider(email: string): Promise<ProviderMatch | null> {
  const domain = emailDomain(email);
  if (!domain) throw new Error('Enter a valid email address.');
  await clearProviderCache();
  const result = await fetchProvider(email);
  remember(domain, result);
  return result;
}

const updating = new Set<string>();
export async function updateProviderInBackground(email: string): Promise<void> {
  if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) return;
  const domain = emailDomain(email);
  if (!domain || updating.has(domain) || customProviders()[domain]) return;
  type UpdateState = { next: number; failures: number };
  const updates = readStorage<Record<string, UpdateState | number>>(UPDATE_KEY, {});
  const previous = updates[domain];
  const last = typeof previous === 'number' ? { next: previous, failures: 0 } : previous;
  if ((last?.next ?? 0) > Date.now()) return;
  updating.add(domain);
  let success = false;
  try {
    const result = await fetchProvider(email);
    if (result) { remember(domain, result); success = true; }
  } catch {
    // Keep the bundled configuration and retry on the next launch.
  } finally {
    const failures = success ? 0 : Math.min((last?.failures ?? 0) + 1, 6);
    const delay = success ? 24 * 3600_000 : Math.min(15 * 60_000 * 2 ** (failures - 1), 6 * 3600_000);
    writeStorage(UPDATE_KEY, { ...readStorage<Record<string, UpdateState | number>>(UPDATE_KEY, {}), [domain]: { next: Date.now() + delay, failures } });
    updating.delete(domain);
  }
}
