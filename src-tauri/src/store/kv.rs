//! 冷配置持久化（PersistKV）：存于 verba.sqlite 的 kv 表；
//! 首次读取时若 kv 为空且旧 JSON 文件存在，则迁移入库并把旧文件改名为 `.bak`。

use std::path::Path;

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::error::AppResult;
use crate::store::db::VerbaDb;

/// 读取：优先 kv，其次旧 JSON 文件（读取后迁移入库）。
pub fn load<T: DeserializeOwned>(db: &VerbaDb, store: &str, legacy: &Path) -> AppResult<Option<T>> {
    if let Some(data) = db.kv_get(store)? {
        if let Ok(value) = serde_json::from_slice::<T>(&data) {
            return Ok(Some(value));
        }
    }
    match std::fs::read(legacy) {
        Ok(legacy_data) => match serde_json::from_slice::<T>(&legacy_data) {
            Ok(value) => {
                db.kv_set(store, Some(&legacy_data))?;
                migrate_aside(legacy);
                Ok(Some(value))
            }
            Err(_) => Ok(None),
        },
        Err(_) => Ok(None),
    }
}

/// 保存：编码后写入 kv。
pub fn save<T: Serialize>(db: &VerbaDb, value: &T, store: &str) -> AppResult<()> {
    let data = serde_json::to_vec(value)?;
    db.kv_set(store, Some(&data))?;
    Ok(())
}

fn migrate_aside(legacy: &Path) {
    if !legacy.exists() {
        return;
    }
    let backup = legacy.with_extension("json.bak");
    let _ = std::fs::remove_file(&backup);
    let _ = std::fs::rename(legacy, backup);
}
