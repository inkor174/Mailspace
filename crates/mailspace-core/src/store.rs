use crate::model::{Account, AuthType, Encryption, MessageFilter, MessageSummary};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS accounts (
                id TEXT PRIMARY KEY, email TEXT NOT NULL, name TEXT NOT NULL,
                host TEXT NOT NULL, port INTEGER NOT NULL, encryption TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1, status TEXT NOT NULL DEFAULT 'connected',
                last_sync TEXT, auth_type TEXT NOT NULL DEFAULT 'password',
                login_username TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE IF NOT EXISTS mailboxes (
                account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                name TEXT NOT NULL, uidvalidity INTEGER NOT NULL, last_uid INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY(account_id, name)
            );
            CREATE TABLE IF NOT EXISTS messages (
                id INTEGER PRIMARY KEY, account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                mailbox TEXT NOT NULL, uidvalidity INTEGER NOT NULL, uid INTEGER NOT NULL,
                sender TEXT NOT NULL DEFAULT '', subject TEXT NOT NULL DEFAULT '',
                snippet TEXT NOT NULL DEFAULT '', date TEXT NOT NULL DEFAULT '',
                is_read INTEGER NOT NULL DEFAULT 0, has_attachments INTEGER NOT NULL DEFAULT 0,
                flagged INTEGER NOT NULL DEFAULT 0,
                UNIQUE(account_id, mailbox, uidvalidity, uid)
            );
            CREATE INDEX IF NOT EXISTS idx_messages_inbox ON messages(mailbox, date DESC);
        ")?;
        let columns = conn
            .prepare("PRAGMA table_info(accounts)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if !columns.iter().any(|name| name == "auth_type") {
            conn.execute(
                "ALTER TABLE accounts ADD COLUMN auth_type TEXT NOT NULL DEFAULT 'password'",
                [],
            )?;
        }
        if !columns.iter().any(|name| name == "login_username") {
            conn.execute(
                "ALTER TABLE accounts ADD COLUMN login_username TEXT NOT NULL DEFAULT ''",
                [],
            )?;
        }
        Ok(Self { conn })
    }

    pub fn add_account(&self, account: &Account) -> rusqlite::Result<()> {
        self.conn.execute("INSERT INTO accounts (id,email,name,host,port,encryption,enabled,status,last_sync,auth_type,login_username) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![account.id, account.email, account.name, account.host, account.port,
                match account.encryption { Encryption::Tls => "tls", Encryption::Starttls => "starttls" },
                account.enabled, account.status, account.last_sync,
                match account.auth_type { AuthType::Password => "password", AuthType::Google => "google" }, account.login_username])?;
        Ok(())
    }

    pub fn accounts(&self) -> rusqlite::Result<Vec<Account>> {
        let mut stmt = self.conn.prepare("SELECT a.id,a.email,a.name,a.host,a.port,a.encryption,a.enabled,a.status,a.last_sync,a.auth_type,a.login_username,
            (SELECT COUNT(*) FROM messages m WHERE m.account_id=a.id AND UPPER(m.mailbox)='INBOX' AND m.is_read=0)
            FROM accounts a ORDER BY a.name")?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Account {
                    id: r.get(0)?,
                    email: r.get(1)?,
                    login_username: {
                        let value: String = r.get(10)?;
                        if value.is_empty() {
                            r.get(1)?
                        } else {
                            value
                        }
                    },
                    name: r.get(2)?,
                    host: r.get(3)?,
                    port: r.get(4)?,
                    encryption: if r.get::<_, String>(5)? == "starttls" {
                        Encryption::Starttls
                    } else {
                        Encryption::Tls
                    },
                    auth_type: if r.get::<_, String>(9)? == "google" {
                        AuthType::Google
                    } else {
                        AuthType::Password
                    },
                    enabled: r.get(6)?,
                    status: r.get(7)?,
                    last_sync: r.get(8)?,
                    unread: r.get(11)?,
                })
            })?
            .collect();
        rows
    }

    pub fn account(&self, id: &str) -> rusqlite::Result<Option<Account>> {
        Ok(self.accounts()?.into_iter().find(|a| a.id == id))
    }

    pub fn delete_account(&self, id: &str, purge: bool) -> rusqlite::Result<()> {
        if purge {
            self.conn
                .execute("DELETE FROM accounts WHERE id=?1", [id])?;
        } else {
            self.conn.execute(
                "UPDATE accounts SET enabled=0,status='disconnected' WHERE id=?1",
                [id],
            )?;
        }
        Ok(())
    }

    pub fn enable_account(&self, id: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE accounts SET enabled=1,status='connected' WHERE id=?1",
            [id],
        )?;
        Ok(())
    }

    pub fn set_status(&self, id: &str, status: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE accounts SET status=?2 WHERE id=?1",
            params![id, status],
        )?;
        Ok(())
    }

    pub fn finish_sync(&self, id: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE accounts SET status='connected',last_sync=?2 WHERE id=?1",
            params![id, chrono::Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn cursor(&self, account_id: &str, mailbox: &str) -> rusqlite::Result<Option<(u32, u32)>> {
        self.conn
            .query_row(
                "SELECT uidvalidity,last_uid FROM mailboxes WHERE account_id=?1 AND name=?2",
                params![account_id, mailbox],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
    }

    pub fn set_cursor(
        &mut self,
        account_id: &str,
        mailbox: &str,
        uidvalidity: u32,
        last_uid: u32,
    ) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        let old: Option<u32> = tx
            .query_row(
                "SELECT uidvalidity FROM mailboxes WHERE account_id=?1 AND name=?2",
                params![account_id, mailbox],
                |r| r.get(0),
            )
            .optional()?;
        if old.is_some_and(|v| v != uidvalidity) {
            tx.execute(
                "DELETE FROM messages WHERE account_id=?1 AND mailbox=?2",
                params![account_id, mailbox],
            )?;
        }
        tx.execute("INSERT INTO mailboxes(account_id,name,uidvalidity,last_uid) VALUES (?1,?2,?3,?4)
            ON CONFLICT(account_id,name) DO UPDATE SET uidvalidity=excluded.uidvalidity,last_uid=excluded.last_uid",
            params![account_id,mailbox,uidvalidity,last_uid])?;
        tx.commit()
    }

    pub fn upsert_message(
        &self,
        message: &MessageSummary,
        uidvalidity: u32,
    ) -> rusqlite::Result<()> {
        self.conn.execute("INSERT INTO messages(account_id,mailbox,uidvalidity,uid,sender,subject,snippet,date,is_read,has_attachments,flagged)
            VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
            ON CONFLICT(account_id,mailbox,uidvalidity,uid) DO UPDATE SET
            sender=excluded.sender,subject=excluded.subject,snippet=excluded.snippet,date=excluded.date,
            is_read=excluded.is_read,has_attachments=excluded.has_attachments,flagged=excluded.flagged",
            params![message.account_id,message.mailbox,uidvalidity,message.uid,message.sender,message.subject,
                message.snippet,message.date,message.is_read,message.has_attachments,message.flagged])?;
        Ok(())
    }

    pub fn messages(&self, filter: &MessageFilter) -> rusqlite::Result<Vec<MessageSummary>> {
        let pattern = format!("%{}%", filter.query.as_deref().unwrap_or(""));
        let mut stmt = self.conn.prepare("SELECT m.id,m.account_id,a.email,m.mailbox,m.uid,m.sender,m.subject,m.snippet,m.date,m.is_read,m.has_attachments,m.flagged
            FROM messages m JOIN accounts a ON a.id=m.account_id
            WHERE UPPER(m.mailbox)='INBOX'
            AND (?1 IS NULL OR m.account_id=?1)
            AND (?2=0 OR m.is_read=0) AND (?3=0 OR m.has_attachments=1) AND (?4=0 OR m.flagged=1)
            AND (m.sender LIKE ?5 OR m.subject LIKE ?5 OR m.snippet LIKE ?5)
            ORDER BY m.date DESC,m.id DESC LIMIT ?6 OFFSET ?7")?;
        let rows = stmt
            .query_map(
                params![
                    filter.account_id,
                    filter.unread_only,
                    filter.attachments_only,
                    filter.flagged_only,
                    pattern,
                    filter.limit.unwrap_or(50).min(200),
                    filter.offset.unwrap_or(0)
                ],
                |r| {
                    Ok(MessageSummary {
                        id: r.get(0)?,
                        account_id: r.get(1)?,
                        account_email: r.get(2)?,
                        mailbox: r.get(3)?,
                        uid: r.get(4)?,
                        sender: r.get(5)?,
                        subject: r.get(6)?,
                        snippet: r.get(7)?,
                        date: r.get(8)?,
                        is_read: r.get(9)?,
                        has_attachments: r.get(10)?,
                        flagged: r.get(11)?,
                    })
                },
            )?
            .collect();
        rows
    }

    pub fn message(&self, id: i64) -> rusqlite::Result<Option<MessageSummary>> {
        let mut stmt = self.conn.prepare("SELECT m.id,m.account_id,a.email,m.mailbox,m.uid,m.sender,m.subject,m.snippet,m.date,m.is_read,m.has_attachments,m.flagged FROM messages m JOIN accounts a ON a.id=m.account_id WHERE m.id=?1")?;
        stmt.query_row([id], |r| {
            Ok(MessageSummary {
                id: r.get(0)?,
                account_id: r.get(1)?,
                account_email: r.get(2)?,
                mailbox: r.get(3)?,
                uid: r.get(4)?,
                sender: r.get(5)?,
                subject: r.get(6)?,
                snippet: r.get(7)?,
                date: r.get(8)?,
                is_read: r.get(9)?,
                has_attachments: r.get(10)?,
                flagged: r.get(11)?,
            })
        })
        .optional()
    }

    pub fn message_epoch(&self, id: i64) -> rusqlite::Result<Option<u32>> {
        self.conn
            .query_row("SELECT uidvalidity FROM messages WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .optional()
    }

    pub fn set_message_flag(&self, id: i64, flag: &str, enabled: bool) -> rusqlite::Result<()> {
        let column = match flag {
            "seen" => "is_read",
            "flagged" => "flagged",
            _ => return Err(rusqlite::Error::InvalidParameterName(flag.into())),
        };
        self.conn.execute(
            &format!("UPDATE messages SET {column}=?2 WHERE id=?1"),
            params![id, enabled],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrates_existing_password_accounts() {
        let path = std::env::temp_dir().join(format!("mailspace-migration-{}.db", uuid::Uuid::new_v4()));
        let legacy = Connection::open(&path).unwrap();
        legacy.execute_batch("CREATE TABLE accounts (id TEXT PRIMARY KEY, email TEXT NOT NULL, name TEXT NOT NULL, host TEXT NOT NULL, port INTEGER NOT NULL, encryption TEXT NOT NULL, enabled INTEGER NOT NULL, status TEXT NOT NULL, last_sync TEXT); INSERT INTO accounts VALUES ('old', 'old@example.com', 'Old', 'imap.example.com', 993, 'tls', 1, 'connected', NULL);").unwrap();
        drop(legacy);
        let db = Store::open(&path).unwrap();
        let account = db.account("old").unwrap().unwrap();
        assert_eq!(account.auth_type, AuthType::Password);
        assert_eq!(account.login_username, "old@example.com");
        drop(db);
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn uidvalidity_change_removes_old_messages() {
        let mut db = Store::open(Path::new(":memory:")).unwrap();
        db.add_account(&Account {
            id: "a".into(),
            email: "a@example.com".into(),
            login_username: "a@example.com".into(),
            name: "A".into(),
            host: "h".into(),
            port: 993,
            encryption: Encryption::Tls,
            auth_type: AuthType::Password,
            enabled: true,
            status: "connected".into(),
            last_sync: None,
            unread: 0,
        })
        .unwrap();
        db.set_cursor("a", "INBOX", 1, 42).unwrap();
        db.upsert_message(
            &MessageSummary {
                id: 0,
                account_id: "a".into(),
                account_email: "a@example.com".into(),
                mailbox: "INBOX".into(),
                uid: 42,
                sender: "x".into(),
                subject: "test".into(),
                snippet: "".into(),
                date: "2026-01-01".into(),
                is_read: false,
                has_attachments: false,
                flagged: false,
            },
            1,
        )
        .unwrap();
        assert_eq!(db.messages(&MessageFilter::default()).unwrap().len(), 1);
        db.set_cursor("a", "INBOX", 2, 0).unwrap();
        assert!(db.messages(&MessageFilter::default()).unwrap().is_empty());
    }
}
