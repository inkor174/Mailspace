use std::path::Path;

const KEY_SERVICE: &str = "MailSpace";
const DATABASE_KEY: &str = "database-encryption-key-v1";

pub fn database_key(database_path: &Path) -> Result<String, String> {
    let entry = keyring::Entry::new(KEY_SERVICE, DATABASE_KEY)
        .map_err(|_| "Windows Credential Manager is unavailable.")?;
    match entry.get_password() {
        Ok(key) if valid_database_key(&key) => Ok(key),
        Ok(_) => Err(
            "The local database key is damaged. Restore the credential before opening MailSpace."
                .into(),
        ),
        Err(keyring::Error::NoEntry) => {
            if database_path.exists() && !crate::store::is_plaintext_database(database_path)? {
                return Err("The encrypted mail database exists, but its key is missing from the system credential store.".into());
            }
            let mut random = [0u8; 32];
            getrandom::getrandom(&mut random)
                .map_err(|_| "Could not generate a secure database key.")?;
            let key = random
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            entry
                .set_password(&key)
                .map_err(|_| "Could not save the database key in the system credential store.")?;
            Ok(key)
        }
        Err(_) => Err(
            "The system credential store is unavailable. MailSpace cannot open mail data safely."
                .into(),
        ),
    }
}

pub(crate) fn valid_database_key(key: &str) -> bool {
    key.len() == 64 && key.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_database_key_format() {
        assert!(valid_database_key(&"ab".repeat(32)));
        assert!(!valid_database_key("short"));
        assert!(!valid_database_key(&"xx".repeat(32)));
    }
}
