import { describe, expect, it } from 'vitest';
import { accountInputSchema, providerSettings } from './api';
import { emailDomain, ispdbInfo, lookupProvider, resolveLoginUsername, knownProvider, saveCustomProvider, deleteCustomProvider } from './providers';

describe('account configuration', () => {
  it('uses a known provider only for its exact domain', () => {
    expect(providerSettings('a@gmail.com')?.host).toBe('imap.gmail.com');
    expect(providerSettings('a@inbox.ru')?.host).toBe('imap.mail.ru');
    expect(providerSettings('a@ya.ru')?.host).toBe('imap.yandex.ru');
    expect(providerSettings('a@outlook.com')?.host).toBe('outlook.office365.com');
    for (const domain of ['durovmail.com', 'firstmailprime.com', 'fmze.net', 'otpzmail.com']) {
      expect(providerSettings(`a@${domain}`)).toEqual({ host: 'imap.firstmail.ltd', port: 993, encryption: 'tls' });
    }
    expect(providerSettings('a@gmail.com.evil.example')).toBeNull();
    expect(emailDomain('a@bad domain.com')).toBeNull();
  });
  it('resolves built-in providers without a network request', async () => {
    expect((await lookupProvider('a@icloud.com'))?.source).toBe('local');
    expect(ispdbInfo.domainCount).toBeGreaterThan(800);
    expect((await lookupProvider('a@163.com'))?.source).toBe('ispdb-local');
    expect((await lookupProvider('a@rocketmail.com'))?.host).toBe('imap.mail.yahoo.com');
    expect(resolveLoginUsername('%EMAILLOCALPART%', 'hello@example.com')).toBe('hello');
    expect(resolveLoginUsername('%UNKNOWN%', 'hello@example.com')).toBeNull();
  });
  it('rejects invalid ports and email addresses', () => {
    expect(accountInputSchema.safeParse({email:'bad',name:'A',host:'imap.example.com',port:0,encryption:'tls',password:'x'}).success).toBe(false);
  });
  it('resolves an ISPDB domain alias and a custom IMAP port', () => {
    expect(knownProvider('a@online.de')?.host).toBe(knownProvider('a@kundenserver.de')?.host);
    const storage = new Map<string, string>();
    const original = globalThis.localStorage;
    Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: {
      getItem: (key: string) => storage.get(key) ?? null,
      setItem: (key: string, value: string) => { storage.set(key, value); },
      removeItem: (key: string) => { storage.delete(key); },
    } });
    try {
      saveCustomProvider('example.com', { name: 'Example', host: 'imap.example.com', port: 1993, encryption: 'tls', usernamePattern: '%EMAILLOCALPART%', authMethods: ['password-cleartext'], source: 'custom' });
      expect(knownProvider('a@example.com')?.port).toBe(1993);
      expect(knownProvider('a@example.com')?.requiresConfirmation).toBe(true);
      expect(() => saveCustomProvider('evil.example', { name: 'Bad', host: 'localhost', port: 143, encryption: 'starttls', usernamePattern: '%EMAILADDRESS%', authMethods: [], source: 'custom' })).toThrow();
      deleteCustomProvider('example.com');
      expect(knownProvider('a@example.com')).toBeNull();
    } finally {
      Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: original });
    }
  });
});
