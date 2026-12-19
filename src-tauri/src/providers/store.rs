//! 服务商 / 模型仓库：CRUD + Key 存取 + JSON(kv) 持久化。

use std::path::PathBuf;
use std::sync::Arc;

use crate::error::{AppError, AppResult};
use crate::providers::keychain;
use crate::store::db::VerbaDb;
use crate::store::kv;
use crate::store::models::{ModelConfig, ModelKind, Provider};

pub struct ProvidersStore {
    db: Arc<VerbaDb>,
    data_dir: PathBuf,
    pub providers: Vec<Provider>,
    pub models: Vec<ModelConfig>,
    pub summary_model_id: Option<String>,
}

impl ProvidersStore {
    pub fn new(db: Arc<VerbaDb>, data_dir: PathBuf) -> Self {
        let mut store = Self {
            db,
            data_dir,
            providers: Vec::new(),
            models: Vec::new(),
            summary_model_id: None,
        };
        store.load();
        store
    }

    fn providers_path(&self) -> PathBuf {
        self.data_dir.join("providers.json")
    }
    fn models_path(&self) -> PathBuf {
        self.data_dir.join("models.json")
    }

    fn load(&mut self) {
        if let Ok(Some(list)) = kv::load::<Vec<Provider>>(&self.db, "providers", &self.providers_path())
        {
            self.providers = list;
        }
        if let Ok(Some(list)) = kv::load::<Vec<ModelConfig>>(&self.db, "models", &self.models_path()) {
            self.models = list;
        }
    }

    fn save(&self) -> AppResult<()> {
        kv::save(&self.db, &self.providers, "providers")?;
        kv::save(&self.db, &self.models, "models")?;
        Ok(())
    }

    // ---------- 查询 ----------

    pub fn provider(&self, id: &str) -> Option<&Provider> {
        self.providers.iter().find(|p| p.id == id)
    }

    pub fn model(&self, id: &str) -> Option<&ModelConfig> {
        self.models.iter().find(|m| m.id == id)
    }

    pub fn models_for_kind(&self, kind: ModelKind) -> Vec<&ModelConfig> {
        self.models.iter().filter(|m| m.kind == kind).collect()
    }

    pub fn get_key(&self, provider: &Provider) -> Option<String> {
        keychain::read(&provider.keychain_account)
    }

    // ---------- 服务商 CRUD ----------

    pub fn add_provider(&mut self, name: &str, base_url: &str, api_key: &str) -> AppResult<Provider> {
        let provider = Provider::new(name.to_string(), normalize_base_url(base_url));
        if !api_key.is_empty() {
            keychain::save(&provider.keychain_account, api_key)?;
        }
        self.providers.push(provider.clone());
        self.save()?;
        Ok(provider)
    }

    pub fn update_provider(
        &mut self,
        mut provider: Provider,
        new_key: Option<String>,
    ) -> AppResult<()> {
        let idx = self
            .providers
            .iter()
            .position(|p| p.id == provider.id)
            .ok_or_else(|| AppError::msg("服务商不存在"))?;
        provider.base_url = normalize_base_url(&provider.base_url);
        if let Some(key) = new_key {
            if !key.is_empty() {
                keychain::save(&provider.keychain_account, &key)?;
            }
        }
        self.providers[idx] = provider;
        self.save()
    }

    pub fn remove_provider(&mut self, id: &str) -> AppResult<()> {
        if let Some(provider) = self.provider(id) {
            let account = provider.keychain_account.clone();
            self.providers.retain(|p| p.id != id);
            self.models.retain(|m| m.provider_id != id);
            keychain::delete(&account);
        }
        if let Some(sid) = &self.summary_model_id {
            if self.model(sid).is_none() {
                self.summary_model_id = None;
            }
        }
        self.save()
    }

    // ---------- 模型 CRUD ----------

    pub fn add_model(&mut self, model: ModelConfig) -> AppResult<ModelConfig> {
        self.models.push(model.clone());
        self.save()?;
        Ok(model)
    }

    pub fn update_model(&mut self, model: ModelConfig) -> AppResult<()> {
        let idx = self
            .models
            .iter()
            .position(|m| m.id == model.id)
            .ok_or_else(|| AppError::msg("模型不存在"))?;
        self.models[idx] = model;
        self.save()
    }

    pub fn remove_model(&mut self, id: &str) -> AppResult<()> {
        self.models.retain(|m| m.id != id);
        if self.summary_model_id.as_deref() == Some(id) {
            self.summary_model_id = None;
        }
        self.save()
    }
}

/// 由根地址拼接完整 endpoint（兼容 OpenAI / DeepSeek / Ollama 等）。
pub fn chat_endpoint(provider: &Provider) -> String {
    format!("{}/v1/chat/completions", provider.base_url)
}

pub fn embeddings_endpoint(provider: &Provider) -> String {
    format!("{}/v1/embeddings", provider.base_url)
}

fn normalize_base_url(url: &str) -> String {
    let mut s = url.trim().to_string();
    while s.ends_with('/') {
        s.pop();
    }
    s
}
