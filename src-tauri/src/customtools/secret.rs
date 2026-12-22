//! 自定义工具命名密钥：名称列表存 kv，值存系统钥匙串。

use crate::error::AppResult;
use crate::providers::keychain;
use crate::store::db::VerbaDb;
use crate::store::kv;

const ACCOUNT_PREFIX: &str = "customtool.secret.";
const STORE_KEY: &str = "customtoolsecrets";

pub fn value(name: &str) -> Option<String> {
    keychain::read(&format!("{ACCOUNT_PREFIX}{name}"))
}

pub fn set(db: &VerbaDb, name: &str, value: &str) -> AppResult<bool> {
    let n = name.trim();
    if n.is_empty() {
        return Ok(false);
    }
    keychain::save(&format!("{ACCOUNT_PREFIX}{n}"), value)?;
    let mut names = list(db);
    if !names.iter().any(|x| x == n) {
        names.push(n.to_string());
        names.sort();
        kv::save(db, &names, STORE_KEY)?;
    }
    Ok(true)
}

pub fn remove(db: &VerbaDb, name: &str) {
    keychain::delete(&format!("{ACCOUNT_PREFIX}{name}"));
    let mut names = list(db);
    names.retain(|x| x != name);
    let _ = kv::save(db, &names, STORE_KEY);
}

/// 重命名命名密钥（迁移钥匙串条目与名称列表）。
pub fn rename(db: &VerbaDb, from: &str, to: &str) -> AppResult<bool> {
    let to = to.trim();
    if to.is_empty() || from == to {
        return Ok(false);
    }
    let val = value(from).unwrap_or_default();
    keychain::delete(&format!("{ACCOUNT_PREFIX}{from}"));
    keychain::save(&format!("{ACCOUNT_PREFIX}{to}"), &val)?;
    let mut names = list(db);
    names.retain(|x| x != from && x != to);
    names.push(to.to_string());
    names.sort();
    kv::save(db, &names, STORE_KEY)?;
    Ok(true)
}

pub fn list(db: &VerbaDb) -> Vec<String> {
    let legacy = std::path::PathBuf::new();
    kv::load::<Vec<String>>(db, STORE_KEY, &legacy)
        .ok()
        .flatten()
        .unwrap_or_default()
}
