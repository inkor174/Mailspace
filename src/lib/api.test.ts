import { describe, expect, it } from 'vitest';
import { accountInputSchema, providerSettings } from './api';
import { emailDomain, ispdbInfo, lookupProvider, resolveLoginUsername } from './providers';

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
});
