import { describe, expect, it } from 'vitest';
import { accountInputSchema, providerSettings } from './api';

describe('account configuration', () => {
  it('uses a known provider only for its exact domain', () => {
    expect(providerSettings('a@gmail.com')?.host).toBe('imap.gmail.com');
    expect(providerSettings('a@gmail.com.evil.example')).toBeNull();
  });
  it('rejects invalid ports and email addresses', () => {
    expect(accountInputSchema.safeParse({email:'bad',name:'A',host:'imap.example.com',port:0,encryption:'tls',password:'x'}).success).toBe(false);
  });
});
