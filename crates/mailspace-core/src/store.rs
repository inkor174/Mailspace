use crate::model::{Account, AuthType, Encryption, MessageFilter, MessageSummary};
use rusqlite::{params, Connection, OptionalExtension};
use std::{io::Read, path::Path};

pub fn is_plaintext_database(path: &Path) -> Result<bool, String> {
    let mut file = std::fs::File::open(path).map_err(|_| "Could not inspect the mail database.")?;
    if file
        .metadata()
        .map_err(|_| "Could not inspect the mail database.")?
        .len()
        == 0
    {
        return Ok(true);
    }
    let mut header = [0u8; 16];
    file.read_exact(&mut header)
        .map_err(|_| "The mail database header is damaged.")?;
    Ok(&header == b"SQLite format 3\0")
}

fn keyed_connection(path: &Path, key: &str) -> Result<Connection, String> {
    if !crate::vault::valid_database_key(key) {
        return Err("The mail database key is invalid.".into());
    }
    let conn = Connection::open(path).map_err(|_| "Could not open the mail database.")?;
    conn.execute_batch(&format!(
        "PRAGMA key = '{key}'; PRAGMA cipher_memory_security = ON;"
    ))
    .map_err(|_| "Could not unlock the mail database.")?;
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |row| {
        row.get::<_, i64>(0)
    })
    .map_err(|_| {
        "Could not unlock the encrypted mail database. Check the system credential store."
    })?;
    Ok(conn)
}

fn migrate_plaintext(path: &Path, key: &str) -> Result<(), String> {
    let target = path.with_extension("encrypted-new");
    let backup = path.with_extension("plaintext-backup");
    if backup.exists() {
        return Err(
            "A previous mail database migration needs recovery before MailSpace can start.".into(),
        );
    }
    if target.exists() {
        std::fs::remove_file(&target)
            .map_err(|_| "Could not remove an incomplete encrypted database.")?;
    }
    let source =
        Connection::open(path).map_err(|_| "Could not open the existing mail database.")?;
    source
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode=DELETE;")
        .map_err(|_| "Could not checkpoint the existing mail database.")?;
    source
        .execute(
            "ATTACH DATABASE ?1 AS encrypted KEY ?2",
            params![target.to_string_lossy(), key],
        )
        .map_err(|_| "Could not create an encrypted mail database.")?;
    source
        .execute_batch("SELECT sqlcipher_export('encrypted'); DETACH DATABASE encrypted;")
        .map_err(|_| "Could not encrypt the existing mail database.")?;
    drop(source);
    let verified = keyed_connection(&target, key)?;
    verified
        .query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))
        .and_then(|result| {
            if result == "ok" {
                Ok(())
            } else {
                Err(rusqlite::Error::InvalidQuery)
            }
        })
        .map_err(|_| "The encrypted mail database failed integrity verification.")?;
    drop(verified);
    std::fs::rename(path, &backup)
        .map_err(|_| "Could not preserve the original mail database during migration.")?;
    if std::fs::rename(&target, path).is_err() {
        let _ = std::fs::rename(&backup, path);
        return Err(
            "Could not finish the mail database migration; the original was restored.".into(),
        );
    }
    for extension in ["db-wal", "db-shm"] {
        let _ = std::fs::remove_file(path.with_extension(extension));
    }
    std::fs::remove_file(&backup).map_err(|_| {
        "The encrypted database is ready, but the old plaintext copy could not be removed."
    })?;
    Ok(())
}

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open_encrypted(path: &Path, key: &str) -> Result<Self, String> {
        let backup = path.with_extension("plaintext-backup");
        if !path.exists() && backup.exists() {
            std::fs::rename(&backup, path)
                .map_err(|_| "Could not recover the mail database migration.")?;
        }
        if path.exists() && is_plaintext_database(path)? {
            if std::fs::metadata(path)
                .map_err(|_| "Could not inspect the mail database.")?
                .len()
                == 0
            {
                std::fs::remove_file(path)
                    .map_err(|_| "Could not initialize the mail database.")?;
            } else {
                migrate_plaintext(path, key)?;
            }
        }
        let conn = keyed_connection(path, key)?;
        if backup.exists() {
            std::fs::remove_file(backup)
                .map_err(|_| "An old plaintext database copy could not be removed.")?;
        }
        conn.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA secure_delete=ON;")
            .map_err(|_| "Could not configure encrypted mail storage.")?;
        Self::from_connection(conn)
            .map_err(|_| "Could not initialize the encrypted mail database.".into())
    }

    #[cfg(test)]
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        Self::from_connection(conn)
    }

    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.execute_batch("PRAGMA foreign_keys=ON;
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
        let path =
            std::env::temp_dir().join(format!("mailspace-migration-{}.db", uuid::Uuid::new_v4()));
        let legacy = Connection::open(&path).unwrap();
        legacy.execute_batch("CREATE TABLE accounts (id TEXT PRIMARY KEY, email TEXT NOT NULL, name TEXT NOT NULL, host TEXT NOT NULL, port INTEGER NOT NULL, encryption TEXT NOT NULL, enabled INTEGER NOT NULL, status TEXT NOT NULL, last_sync TEXT); INSERT INTO accounts VALUES ('old', 'old@example.com', 'Old', 'imap.example.com', 993, 'tls', 1, 'connected', NULL);").unwrap();
        drop(legacy);
        let key = "ab".repeat(32);
        let db = Store::open_encrypted(&path, &key).unwrap();
        let account = db.account("old").unwrap().unwrap();
        assert_eq!(account.auth_type, AuthType::Password);
        assert_eq!(account.login_username, "old@example.com");
        drop(db);
        assert!(!is_plaintext_database(&path).unwrap());
        let reopened = Store::open_encrypted(&path, &key).unwrap();
        assert_eq!(
            reopened.account("old").unwrap().unwrap().login_username,
            "old@example.com"
        );
        drop(reopened);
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
