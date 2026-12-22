//! 护栏：关键词/正则规则，输入/输出范围，拦截或提示。移植自 GuardrailRule/GuardrailStore。

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::AppResult;
use crate::store::db::VerbaDb;
use crate::store::kv;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum GuardrailScope {
    Input,
    Output,
    Both,
}
impl GuardrailScope {
    pub fn includes(self, scope: GuardrailScope) -> bool {
        self == GuardrailScope::Both || self == scope
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum GuardrailAction {
    Block,
    Warn,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GuardrailRule {
    #[serde(default = "new_uuid")]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub pattern: String,
    #[serde(default)]
    pub is_regex: bool,
    #[serde(default = "default_scope")]
    pub scope: GuardrailScope,
    #[serde(default = "default_action")]
    pub action: GuardrailAction,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn new_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn default_scope() -> GuardrailScope {
    GuardrailScope::Both
}
fn default_action() -> GuardrailAction {
    GuardrailAction::Warn
}
fn default_true() -> bool {
    true
}

pub struct GuardrailHit {
    pub rule_name: String,
    pub action: GuardrailAction,
}

pub struct GuardrailStore {
    pub rules: Vec<GuardrailRule>,
}

impl GuardrailStore {
    pub fn new(db: &VerbaDb) -> Self {
        let legacy = std::path::PathBuf::new();
        let rules = kv::load::<Vec<GuardrailRule>>(db, "guardrails", &legacy)
            .ok()
            .flatten()
            .unwrap_or_default();
        Self { rules }
    }

    pub fn save(&self, db: &VerbaDb) -> AppResult<()> {
        kv::save(db, &self.rules, "guardrails")
    }

    pub fn upsert(&mut self, rule: GuardrailRule) -> AppResult<()> {
        if let Some(i) = self.rules.iter().position(|r| r.id == rule.id) {
            self.rules[i] = rule;
        } else {
            self.rules.push(rule);
        }
        Ok(())
    }

    pub fn remove(&mut self, id: &str) -> AppResult<()> {
        self.rules.retain(|r| r.id != id);
        Ok(())
    }

    pub fn check(&self, text: &str, scope: GuardrailScope) -> Option<GuardrailHit> {
        for rule in &self.rules {
            if !rule.enabled || rule.pattern.is_empty() || !rule.scope.includes(scope) {
                continue;
            }
            let matched = if rule.is_regex {
                regex::Regex::new(&rule.pattern)
                    .map(|re| re.is_match(text))
                    .unwrap_or(false)
            } else {
                text.to_lowercase().contains(&rule.pattern.to_lowercase())
            };
            if matched {
                return Some(GuardrailHit {
                    rule_name: if rule.name.is_empty() {
                        rule.pattern.clone()
                    } else {
                        rule.name.clone()
                    },
                    action: rule.action,
                });
            }
        }
        None
    }
}
