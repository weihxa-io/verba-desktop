//! 技能：SKILL.md（frontmatter name/description + 正文指令）。移植自 Skill/SkillStore/SkillFrontmatter。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::i18n::is_english;
use crate::store::db::VerbaDb;
use crate::store::kv;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum SkillSource {
    Builtin,
    User,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub instructions: String,
    pub directory: String,
    pub resources: Vec<String>,
    pub declared_tools: Option<Vec<String>>,
    pub source: SkillSource,
}

struct Parsed {
    name: Option<String>,
    description: Option<String>,
    tools: Option<Vec<String>>,
    body: String,
}

fn parse_frontmatter(text: &str) -> Parsed {
    let normalized = text.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    if lines.first().map(|l| l.trim()) != Some("---") {
        return Parsed {
            name: None,
            description: None,
            tools: None,
            body: text.to_string(),
        };
    }
    let mut name = None;
    let mut description = None;
    let mut tools = None;
    let mut end = None;
    for (i, line) in lines.iter().enumerate().skip(1) {
        if line.trim() == "---" {
            end = Some(i);
            break;
        }
        let Some(colon) = line.find(':') else { continue };
        let key = line[..colon].trim().to_lowercase();
        let mut value = line[colon + 1..].trim().to_string();
        if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
            value = value[1..value.len() - 1].to_string();
        }
        match key.as_str() {
            "name" => name = Some(value),
            "description" => description = Some(value),
            "tools" => tools = Some(parse_list(&value)),
            _ => {}
        }
    }
    let Some(end) = end else {
        return Parsed {
            name: None,
            description: None,
            tools: None,
            body: text.to_string(),
        };
    };
    let body = lines[end + 1..].join("\n").trim().to_string();
    Parsed {
        name,
        description,
        tools,
        body,
    }
}

fn parse_list(raw: &str) -> Vec<String> {
    let mut v = raw.to_string();
    if v.starts_with('[') {
        v = v[1..].to_string();
    }
    if v.ends_with(']') {
        v.pop();
    }
    v.split(',')
        .map(|s| s.trim().trim_matches(['"', '\'']).to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// 解析 SKILL.md 的 name / description / body（供导入 / 生成使用）。
pub fn parse_parts(text: &str) -> (Option<String>, Option<String>, String) {
    let p = parse_frontmatter(text);
    (p.name, p.description, p.body)
}

const BUNDLED: &[(&str, &str, &str)] = &[
    (
        "code-review",
        include_str!("../../resources/skills/code-review/SKILL.md"),
        include_str!("../../resources/skills/code-review/SKILL.en.md"),
    ),
    (
        "meeting-notes",
        include_str!("../../resources/skills/meeting-notes/SKILL.md"),
        include_str!("../../resources/skills/meeting-notes/SKILL.en.md"),
    ),
    (
        "web-research",
        include_str!("../../resources/skills/web-research/SKILL.md"),
        include_str!("../../resources/skills/web-research/SKILL.en.md"),
    ),
    (
        "writing-polish",
        include_str!("../../resources/skills/writing-polish/SKILL.md"),
        include_str!("../../resources/skills/writing-polish/SKILL.en.md"),
    ),
    (
        "html-report",
        include_str!("../../resources/skills/html-report/SKILL.md"),
        include_str!("../../resources/skills/html-report/SKILL.en.md"),
    ),
    (
        "translate",
        include_str!("../../resources/skills/translate/SKILL.md"),
        include_str!("../../resources/skills/translate/SKILL.en.md"),
    ),
    (
        "summarize",
        include_str!("../../resources/skills/summarize/SKILL.md"),
        include_str!("../../resources/skills/summarize/SKILL.en.md"),
    ),
    (
        "data-analysis",
        include_str!("../../resources/skills/data-analysis/SKILL.md"),
        include_str!("../../resources/skills/data-analysis/SKILL.en.md"),
    ),
    (
        "picture-book",
        include_str!("../../resources/skills/picture-book/SKILL.md"),
        include_str!("../../resources/skills/picture-book/SKILL.en.md"),
    ),
];

const IGNORED: &[&str] = &["SKILL.md", "SKILL.en.md"];

pub struct SkillStore {
    pub skills: Vec<Skill>,
    pub user_dir: PathBuf,
}

impl SkillStore {
    pub fn new(data_dir: &Path) -> Self {
        let user_dir = data_dir.join("skills");
        let mut skills = bundled_skills();
        skills.extend(load_user(&user_dir));
        Self { skills, user_dir }
    }

    pub fn find(&self, id: &str) -> Option<&Skill> {
        self.skills.iter().find(|s| s.id == id)
    }

    /// 技能目录文本（供 system prompt 渐进式披露）。
    pub fn catalog_text(&self, restrict: Option<&HashSet<String>>) -> Option<String> {
        let mut lines = vec![
            if is_english() {
                "You have these skills available. When a task clearly matches one, call load_skill with its name to load its instructions, then follow them:"
            } else {
                "你可以使用以下技能。当任务明确匹配某个技能时，调用 load_skill 载入其指令并遵循："
            }
            .to_string(),
        ];
        let mut any = false;
        for s in &self.skills {
            if let Some(r) = restrict {
                if !r.contains(&s.id) {
                    continue;
                }
            }
            any = true;
            let preview: String = s.description.chars().take(120).collect();
            lines.push(format!("- {}: {}", s.name, preview));
        }
        if any {
            Some(lines.join("\n"))
        } else {
            None
        }
    }

    pub fn read_resource(&self, skill_id: &str, filename: &str) -> Option<String> {
        let skill = self.find(skill_id)?;
        if skill.source == SkillSource::User {
            let safe = filename.replace("..", "");
            let path = Path::new(&skill.directory).join(safe);
            std::fs::read_to_string(path).ok()
        } else {
            bundled_resource_content(skill_id, filename).map(|s| s.to_string())
        }
    }
}

fn bundled_skills() -> Vec<Skill> {
    BUNDLED
        .iter()
        .map(|(id, zh, en)| {
            let raw = if is_english() { *en } else { *zh };
            let parsed = parse_frontmatter(raw);
            Skill {
                id: id.to_string(),
                name: parsed.name.unwrap_or_else(|| id.to_string()),
                description: parsed.description.unwrap_or_default(),
                instructions: parsed.body,
                directory: format!("(builtin)/{id}"),
                resources: bundled_resources(id),
                declared_tools: parsed.tools,
                source: SkillSource::Builtin,
            }
        })
        .collect()
}

/// 内置技能的资源文件名列表。
fn bundled_resources(id: &str) -> Vec<String> {
    match id {
        "html-report" => vec!["report.css".to_string()],
        "picture-book" => vec!["book.css".to_string()],
        _ => Vec::new(),
    }
}

/// 内置技能资源内容（随包内嵌）。
fn bundled_resource_content(id: &str, filename: &str) -> Option<&'static str> {
    match (id, filename) {
        ("html-report", "report.css") => Some(include_str!("../../resources/skills/html-report/report.css")),
        ("picture-book", "book.css") => Some(include_str!("../../resources/skills/picture-book/book.css")),
        _ => None,
    }
}

fn load_user(dir: &Path) -> Vec<Skill> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let id = entry.file_name().to_string_lossy().into_owned();
        let skill_file = if is_english() {
            let en = path.join("SKILL.en.md");
            if en.exists() {
                en
            } else {
                path.join("SKILL.md")
            }
        } else {
            path.join("SKILL.md")
        };
        let Ok(text) = std::fs::read_to_string(&skill_file) else {
            continue;
        };
        let parsed = parse_frontmatter(&text);
        let resources: Vec<String> = std::fs::read_dir(&path)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().is_file())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| !IGNORED.contains(&n.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        out.push(Skill {
            id: id.clone(),
            name: parsed.name.unwrap_or_else(|| id.clone()),
            description: parsed.description.unwrap_or_default(),
            instructions: parsed.body,
            directory: path.to_string_lossy().into_owned(),
            resources,
            declared_tools: parsed.tools,
            source: SkillSource::User,
        });
    }
    out
}

/// 读取技能启用开关（kv "skills"：{ enabled: bool, allowScripts: bool, on: {id: bool} }）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SkillSettings {
    pub enabled: bool,
    pub allow_scripts: bool,
    pub on: std::collections::HashMap<String, bool>,
}

impl Default for SkillSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            allow_scripts: false,
            on: std::collections::HashMap::new(),
        }
    }
}

impl SkillSettings {
    pub fn load(db: &VerbaDb) -> Self {
        let legacy = std::path::PathBuf::new();
        kv::load::<SkillSettings>(db, "skillsSettings", &legacy)
            .ok()
            .flatten()
            .unwrap_or_default()
    }
    pub fn save(&self, db: &VerbaDb) -> crate::error::AppResult<()> {
        kv::save(db, self, "skillsSettings")
    }
    pub fn is_on(&self, id: &str) -> bool {
        self.on.get(id).copied().unwrap_or(true)
    }
}
