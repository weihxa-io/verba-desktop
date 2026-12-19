//! 工具执行进度事件：状态行、运行面板输出。由工具经 mpsc 上报，
//! 工具循环转发为 Tauri 事件（llm://tool-status、run://output）。

use tokio::sync::mpsc::UnboundedSender;

#[derive(Debug, Clone)]
pub enum ToolEvent {
    /// 状态行文本（nil 表示结束）
    Status(Option<String>),
    RunBegin {
        id: String,
        command: String,
        directory: String,
    },
    RunOutput {
        id: String,
        text: String,
    },
    RunEnd {
        id: String,
        exit_code: i32,
        cancelled: bool,
        timed_out: bool,
    },
}

#[derive(Clone)]
pub struct Reporter(pub UnboundedSender<ToolEvent>);

impl Reporter {
    pub fn status(&self, text: Option<String>) {
        let _ = self.0.send(ToolEvent::Status(text));
    }

    pub fn run_begin(&self, command: &str, directory: &str) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        let _ = self.0.send(ToolEvent::RunBegin {
            id: id.clone(),
            command: command.to_string(),
            directory: directory.to_string(),
        });
        id
    }

    pub fn run_output(&self, id: &str, text: String) {
        let _ = self.0.send(ToolEvent::RunOutput {
            id: id.to_string(),
            text,
        });
    }

    pub fn run_end(&self, id: &str, exit_code: i32, cancelled: bool, timed_out: bool) {
        let _ = self.0.send(ToolEvent::RunEnd {
            id: id.to_string(),
            exit_code,
            cancelled,
            timed_out,
        });
    }

    /// 无操作上报器（用于不关心进度的场景）。
    pub fn noop() -> Self {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        // 保持 _rx 存活：泄漏一个接收端
        std::mem::forget(_rx);
        Reporter(tx)
    }
}
