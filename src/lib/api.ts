import { invoke } from '@tauri-apps/api/core';
import { z } from 'zod';

export const isDesktop = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export const accountInputSchema = z.object({
  email: z.email(), name: z.string().trim().min(1), host: z.string().trim().min(1),
  port: z.number().int().min(1).max(65535), encryption: z.enum(['tls', 'starttls']),
  password: z.string().min(1),
});
export type AccountInput = z.infer<typeof accountInputSchema>;

export type Account = Omit<AccountInput, 'password'> & { id: string; enabled: boolean; status: string; lastSync: string | null; unread: number };
export type Message = { id: number; accountId: string; accountEmail: string; mailbox: string; uid: number; sender: string; subject: string; snippet: string; date: string; isRead: boolean; hasAttachments: boolean; flagged: boolean };
export type Attachment = { index: number; filename: string; mimeType: string; size: number };
export type MessageDetail = { summary: Message; from: string; to: string; text: string; html: string | null; attachments: Attachment[]; headers: string };
export type Filter = { accountId?: string; unreadOnly: boolean; attachmentsOnly: boolean; flaggedOnly: boolean; query?: string; limit: number; offset: number };

const desktop = async <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
  if (!isDesktop) throw new Error('Mail access is available in the MailSpace desktop app.');
  return invoke<T>(command, args);
};

export const api = {
  accounts: () => desktop<Account[]>('accounts'),
  messages: (filter: Filter) => desktop<Message[]>('messages', { filter }),
  addAccount: (input: AccountInput) => desktop<Account>('add_account', { input }),
  syncAccount: (id: string, depth = 100) => desktop<number>('sync_account', { id, depth }),
  messageDetail: (id: number) => desktop<MessageDetail>('message_detail', { id }),
  attachment: (id: number, index: number) => desktop<[string, string, string]>('attachment', { id, index }),
  deleteAccount: (id: string, purge: boolean) => desktop<void>('delete_account', { id, purge }),
  reconnectAccount: (id: string, password: string) => desktop<void>('reconnect_account', { id, password }),
  setMessageFlag: (id: number, flag: 'seen' | 'flagged', enabled: boolean) => desktop<void>('set_message_flag', { id, flag, enabled }),
};

export function providerSettings(email: string): { host: string; port: number; encryption: 'tls' } | null {
  const domain = email.split('@')[1]?.trim().toLowerCase();
  const hosts: Record<string, string> = {
    'gmail.com': 'imap.gmail.com', 'googlemail.com': 'imap.gmail.com',
    'outlook.com': 'outlook.office365.com', 'hotmail.com': 'outlook.office365.com', 'live.com': 'outlook.office365.com',
    'yahoo.com': 'imap.mail.yahoo.com', 'icloud.com': 'imap.mail.me.com', 'me.com': 'imap.mail.me.com',
    'yandex.ru': 'imap.yandex.ru', 'ya.ru': 'imap.yandex.ru', 'mail.ru': 'imap.mail.ru',
  };
  return domain && hosts[domain] ? { host: hosts[domain], port: 993, encryption: 'tls' } : null;
}

export function downloadAttachment(filename: string, mimeType: string, encoded: string) {
  const bytes = Uint8Array.from(atob(encoded), c => c.charCodeAt(0));
  const url = URL.createObjectURL(new Blob([bytes], { type: mimeType }));
  const link = document.createElement('a'); link.href = url; link.download = filename; link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
