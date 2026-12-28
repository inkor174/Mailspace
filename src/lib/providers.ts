export type ImapSettings = { host: string; port: number; encryption: 'tls' | 'starttls' };
export type ProviderMatch = ImapSettings & {
  name: string;
  source: 'local' | 'thunderbird';
  requiresOAuth?: boolean;
  unsupportedLogin?: boolean;
};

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
  for (const domain of domains) known.set(domain, { name, host, port: 993, encryption: 'tls', source: 'local', requiresOAuth: name === 'Microsoft' });
}

export function emailDomain(email: string): string | null {
  const domain = email.trim().toLowerCase().match(/^[^\s@]+@([a-z0-9-]+(?:\.[a-z0-9-]+)+)$/i)?.[1];
  return domain ?? null;
}

export function knownProvider(email: string): ProviderMatch | null {
  const domain = emailDomain(email);
  return domain ? known.get(domain) ?? null : null;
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
    if (!/^[a-z0-9-]+(?:\.[a-z0-9-]+)+$/.test(host) || !Number.isInteger(port) || port < 1 || port > 65535 || !encryption) return null;
    return {
      name: (() => { const label = document.querySelector('displayShortName')?.textContent?.trim() || domain; return /^[\x20-\x7e]+$/.test(label) ? label : domain; })(),
      host, port, encryption, source: 'thunderbird' as const,
      requiresOAuth: authentications.length > 0 && authentications.every(item => item === 'oauth2'),
      unsupportedLogin: username !== '%EMAILADDRESS%',
    };
  }).filter((item): item is NonNullable<typeof item> => item !== null);
  return candidates.find(item => item.encryption === 'tls' && !item.unsupportedLogin)
    ?? candidates.find(item => !item.unsupportedLogin)
    ?? candidates[0]
    ?? null;
}
