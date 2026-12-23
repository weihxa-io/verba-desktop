pub mod chrome;
pub mod doc;
pub mod doc_write;
pub mod font;
pub mod image;
pub mod ocr;
pub mod paths;
pub mod proxy;
pub mod render;

/// Windows 下隐藏子进程控制台窗口（release 版否则每次 spawn 闪黑框）。
/// 用法：`crate::platform::no_window(&mut cmd);` 在 spawn 之前调用（非 Windows 为空操作）。
#[allow(unused_variables)]
pub fn no_window(cmd: &mut impl SubprocessCommand) {
    cmd.no_window();
}

/// 统一 tokio/std 两套 Command 的窗口标志设置。
pub trait SubprocessCommand {
    fn no_window(&mut self);
}

impl SubprocessCommand for tokio::process::Command {
    fn no_window(&mut self) {
        // CREATE_NO_WINDOW
        #[cfg(windows)]
        self.creation_flags(0x0800_0000);
    }
}

impl SubprocessCommand for std::process::Command {
    fn no_window(&mut self) {
        // CREATE_NO_WINDOW
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            self.creation_flags(0x0800_0000);
        }
    }
}
