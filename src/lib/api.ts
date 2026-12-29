import { invoke } from '@tauri-apps/api/core';
import { z } from 'zod';
export { providerSettings } from './providers';

export const isDesktop = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export const accountInputSchema = z.object({
  email: z.email(), name: z.string().trim().min(1), host: z.string().trim().min(1),
  loginUsername: z.string().trim().min(1).optional(),
  port: z.number().int().min(1).max(65535), encryption: z.enum(['tls', 'starttls']),
  password: z.string().min(1),
});
export type AccountInput = z.infer<typeof accountInputSchema>;

export type Account = Omit<AccountInput, 'password'> & { id: string; authType: 'password' | 'google'; enabled: boolean; status: string; lastSync: string | null; unread: number };
export type Message = { id: number; accountId: string; accountEmail: string; mailbox: string; uid: number; sender: string; subject: string; snippet: string; date: string; isRead: boolean; hasAttachments: boolean; flagged: boolean };
export type Attachment = { index: number; filename: string; mimeType: string; size: number };
export type MessageDetail = { summary: Message; from: string; to: string; text: string; html: string | null; attachments: Attachment[]; headers: string };
export type Filter = { accountId?: string; labelId?: string; unreadOnly: boolean; attachmentsOnly: boolean; flaggedOnly: boolean; query?: string; limit: number; offset: number };
export type GmailLabel = { id: string; name: string };
export type SecurityStatus = { databaseEncrypted: boolean; credentialStore: string; contentCacheEnabled: boolean; retentionDays: number; telemetryEnabled: boolean; updateSignatureVerified: boolean; appVersion: string; gmailScope: string; accounts: Array<{id: string; email: string; method: string}> };

const desktop = async <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
  if (!isDesktop) throw new Error('Mail access is available in the MailSpace desktop app.');
  return invoke<T>(command, args);
};

export const api = {
  accounts: () => desktop<Account[]>('accounts'),
  messages: (filter: Filter) => desktop<Message[]>('messages', { filter }),
  gmailLabels: (accountId: string) => desktop<GmailLabel[]>('gmail_labels', { accountId }),
  searchGmail: (accountId: string, query: string, labelId: string | undefined, offset: number, limit: number) => desktop<Message[]>('search_gmail', { accountId, query, labelId, offset, limit }),
  securityStatus: () => desktop<SecurityStatus>('security_status'),
  setCachePolicy: (enabled: boolean, days: number) => desktop<void>('set_cache_policy', { enabled, days }),
  clearContentCache: (accountId?: string) => desktop<void>('clear_content_cache', { accountId }),
  revokeGoogleAccount: (id: string, purge: boolean) => desktop<void>('revoke_google_account', { id, purge }),
  openExternalUrl: (address: string) => desktop<void>('open_external_url', { address }),
  addAccount: (input: AccountInput) => desktop<Account>('add_account', { input }),
  addGoogleAccount: (expectedEmail?: string) => desktop<Account>('add_google_account', { expectedEmail }),
  googleOAuthAvailable: () => desktop<boolean>('google_oauth_available'),
  syncAccount: (id: string, depth = 100) => desktop<number>('sync_account', { id, depth }),
  messageDetail: (id: number) => desktop<MessageDetail>('message_detail', { id }),
  attachment: (id: number, index: number) => desktop<[string, string, string]>('attachment', { id, index }),
  deleteAccount: (id: string, purge: boolean) => desktop<void>('delete_account', { id, purge }),
  reconnectAccount: (id: string, password: string) => desktop<void>('reconnect_account', { id, password }),
  reconnectGoogleAccount: (id: string) => desktop<void>('reconnect_google_account', { id }),
  setMessageFlag: (id: number, flag: 'seen' | 'flagged', enabled: boolean) => desktop<void>('set_message_flag', { id, flag, enabled }),
};

export function downloadAttachment(filename: string, _mimeType: string, encoded: string) {
  if (encoded.length > 28_000_000) throw new Error('This attachment exceeds MailSpace’s safe download limit.');
  const bytes = Uint8Array.from(atob(encoded), c => c.charCodeAt(0));
  const safeName = filename.replace(/[\\/:*?"<>|\x00-\x1f]/g, '_').replace(/[. ]+$/g, '').slice(0, 180) || 'attachment';
  const url = URL.createObjectURL(new Blob([bytes], { type: 'application/octet-stream' }));
  const link = document.createElement('a'); link.href = url; link.download = safeName; document.body.append(link); link.click(); link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
