//! 工作区命令配置与项目类型探测。移植自 WorkspaceCommandConfig.swift。

use std::path::Path;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::i18n::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ProjectAction {
    Build,
    Test,
    Run,
    Lint,
}

impl ProjectAction {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "build" => Some(Self::Build),
            "test" => Some(Self::Test),
            "run" => Some(Self::Run),
            "lint" => Some(Self::Lint),
            _ => None,
        }
    }
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Build => t("构建", "Build"),
            Self::Test => t("测试", "Test"),
            Self::Run => t("运行", "Run"),
            Self::Lint => t("静态检查", "Lint"),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCommandConfig {
    pub detected_type: String,
    pub build: Option<String>,
    pub test: Option<String>,
    pub run: Option<String>,
    pub lint: Option<String>,
}

impl WorkspaceCommandConfig {
    pub fn command(&self, action: ProjectAction) -> Option<String> {
        match action {
            ProjectAction::Build => self.build.clone(),
            ProjectAction::Test => self.test.clone(),
            ProjectAction::Run => self.run.clone(),
            ProjectAction::Lint => self.lint.clone(),
        }
    }

    pub fn detected(root: &Path) -> Self {
        let exists = |name: &str| root.join(name).exists();
        let first_ext = |ext: &str| -> Option<String> {
            std::fs::read_dir(root)
                .ok()?
                .flatten()
                .find_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    name.ends_with(ext).then_some(name)
                })
        };

        if exists("Package.swift") {
            return Self {
                detected_type: "Swift Package".into(),
                build: Some("swift build".into()),
                test: Some("swift test".into()),
                run: Some("swift run".into()),
                lint: None,
            };
        }
        if let Some(proj) = first_ext(".xcodeproj").or_else(|| first_ext(".xcworkspace")) {
            let flag = if proj.ends_with(".xcworkspace") {
                "-workspace"
            } else {
                "-project"
            };
            return Self {
                detected_type: "Xcode".into(),
                build: Some(format!("xcodebuild {flag} \"{proj}\" build")),
                test: Some(format!("xcodebuild {flag} \"{proj}\" test")),
                run: None,
                lint: None,
            };
        }
        if exists("package.json") {
            let scripts = read_package_scripts(&root.join("package.json"));
            let has = |k: &str| scripts.iter().any(|s| s == k);
            return Self {
                detected_type: "Node".into(),
                build: has("build").then(|| "npm run build".to_string()),
                test: has("test").then(|| "npm test".to_string()),
                run: if has("start") {
                    Some("npm start".into())
                } else if has("dev") {
                    Some("npm run dev".into())
                } else {
                    None
                },
                lint: has("lint").then(|| "npm run lint".to_string()),
            };
        }
        if exists("Cargo.toml") {
            return Self {
                detected_type: "Cargo".into(),
                build: Some("cargo build".into()),
                test: Some("cargo test".into()),
                run: Some("cargo run".into()),
                lint: Some("cargo clippy".into()),
            };
        }
        if exists("go.mod") {
            return Self {
                detected_type: "Go".into(),
                build: Some("go build ./...".into()),
                test: Some("go test ./...".into()),
                run: Some("go run .".into()),
                lint: Some("go vet ./...".into()),
            };
        }
        if exists("pyproject.toml") || exists("requirements.txt") || exists("setup.py") {
            // Windows 官方 Python 没有 python3.exe（是 python.exe / py.exe）
            let py = if cfg!(windows) { "python" } else { "python3" };
            return Self {
                detected_type: "Python".into(),
                build: None,
                test: Some(format!("{py} -m pytest")),
                run: None,
                lint: Some(format!("{py} -m ruff check .")),
            };
        }
        if exists("Makefile") || exists("makefile") {
            return Self {
                detected_type: "Make".into(),
                build: Some("make".into()),
                test: Some("make test".into()),
                run: Some("make run".into()),
                lint: None,
            };
        }
        Self::default()
    }
}

fn read_package_scripts(path: &Path) -> Vec<String> {
    let Ok(data) = std::fs::read(path) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&data) else {
        return Vec::new();
    };
    json.get("scripts")
        .and_then(|s| s.as_object())
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default()
}
