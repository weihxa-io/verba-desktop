//! API Key 存取：macOS Keychain / Windows 凭据管理器（keyring）。
//! service 固定为 `com.verba.verba`，account 形如 `provider.<uuid>`。

use crate::error::AppResult;

const SERVICE: &str = "com.verba.verba";

pub fn save(account: &str, value: &str) -> AppResult<()> {
    let entry = keyring::Entry::new(SERVICE, account)?;
    entry.set_password(value)?;
    Ok(())
}

pub fn read(account: &str) -> Option<String> {
    let entry = keyring::Entry::new(SERVICE, account).ok()?;
    match entry.get_password() {
        Ok(v) => Some(v),
        Err(keyring::Error::NoEntry) => None,
        Err(_) => None,
    }
}

pub fn delete(account: &str) {
    if let Ok(entry) = keyring::Entry::new(SERVICE, account) {
        let _ = entry.delete_credential();
    }
}
