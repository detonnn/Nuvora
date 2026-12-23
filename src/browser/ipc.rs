//! Typed Rust <-> React IPC contract (with legacy string-command fallback for tab init-scripts).
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type")]
pub enum UiCommand {
    Ready,
    Navigate { input: String },
    Back,
    Forward,
    Reload,
    Stop,
    Home,
    NewTab { private: bool },
    PreCloseTab { id: u32 },
    CloseTab { id: u32 },
    KeyCloseActive,
    SwitchTab { id: u32 },
    CycleTab { delta: i32 },
    SelectTabIndex { index: usize },
    ReopenClosed,
    FocusOmnibox,
    OpenInternal { page: String },
    ToggleBookmark,
    DeleteBookmark { id: i64 },
    ToggleBookmarksBar,
    Zoom { action: String },
    Fullscreen,
    DevTools,
    NewWindow,
    Downloads,
    DownloadPopup { action: String, x: Option<i32>, y: Option<i32>, width: Option<i32> },
    ClearData,
    Print,
    Menu { action: String },
    Window { action: String },
    OmniboxUpdate { query: String, x: i32, y: i32, width: i32 },
    OmniboxClose,
    OmniboxMove { delta: i32 },
    OmniboxPick { index: usize },
    OmniboxAccept { fallback: String },
}

pub fn parse_ipc_message(raw: &str) -> Option<UiCommand> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('{') {
        if let Ok(cmd) = serde_json::from_str::<UiCommand>(trimmed) {
            return Some(cmd);
        }
    }

    // Compact string protocol used by lightweight injected tab shortcut listener
    let (cmd, arg) = trimmed.split_once(':').unwrap_or((trimmed, ""));
    match cmd {
        "ready" => Some(UiCommand::Ready),
        "focus_url" => Some(UiCommand::FocusOmnibox),
        "key_close" => Some(UiCommand::KeyCloseActive),
        "reopen" => Some(UiCommand::ReopenClosed),
        "back" => Some(UiCommand::Back),
        "fwd" => Some(UiCommand::Forward),
        "reload" => Some(UiCommand::Reload),
        "stop" => Some(UiCommand::Stop),
        "home" => Some(UiCommand::Home),
        "new" => Some(UiCommand::NewTab { private: false }),
        "newp" => Some(UiCommand::NewTab { private: true }),
        "newwin" => Some(UiCommand::NewWindow),
        "downloads" => Some(UiCommand::Downloads),
        "print" => Some(UiCommand::Print),
        "fullscreen" => Some(UiCommand::Fullscreen),
        "devtools" => Some(UiCommand::DevTools),
        "nav" => Some(UiCommand::Navigate { input: arg.to_string() }),
        "open" => Some(UiCommand::OpenInternal { page: arg.to_string() }),
        "zoom" => Some(UiCommand::Zoom { action: arg.to_string() }),
        "win" => Some(UiCommand::Window { action: arg.to_string() }),
        "bmbar" if arg == "toggle" => Some(UiCommand::ToggleBookmarksBar),
        "clear" if arg == "data" => Some(UiCommand::ClearData),
        "preclose" => arg.parse().ok().map(|id| UiCommand::PreCloseTab { id }),
        "close" => arg.parse().ok().map(|id| UiCommand::CloseTab { id }),
        "switch" => arg.parse().ok().map(|id| UiCommand::SwitchTab { id }),
        "bookmark" => {
            if arg == "toggle" {
                Some(UiCommand::ToggleBookmark)
            } else {
                arg.strip_prefix("del:")
                    .and_then(|s| s.parse::<i64>().ok())
                    .map(|id| UiCommand::DeleteBookmark { id })
            }
        }
        "menu" => {
            let action = match arg {
                "expand:1" => "expand",
                "expand:0" => "collapse",
                other => other,
            };
            Some(UiCommand::Menu { action: action.to_string() })
        }
        "tab" => {
            if arg == "next" {
                Some(UiCommand::CycleTab { delta: 1 })
            } else if arg == "prev" {
                Some(UiCommand::CycleTab { delta: -1 })
            } else {
                arg.strip_prefix("idx:")
                    .and_then(|s| s.parse::<usize>().ok())
                    .map(|index| UiCommand::SelectTabIndex { index })
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_typed_json_commands() {
        assert_eq!(
            parse_ipc_message(r#"{"type":"NewTab","private":true}"#),
            Some(UiCommand::NewTab { private: true })
        );
        assert_eq!(
            parse_ipc_message(r#"{"type":"Navigate","input":"rust-lang.org"}"#),
            Some(UiCommand::Navigate { input: "rust-lang.org".into() })
        );
        assert_eq!(
            parse_ipc_message(r#"{"type":"Window","action":"max"}"#),
            Some(UiCommand::Window { action: "max".into() })
        );
        assert_eq!(
            parse_ipc_message(r#"{"type":"DownloadPopup","action":"toggle","x":920,"y":78,"width":30}"#),
            Some(UiCommand::DownloadPopup {
                action: "toggle".into(),
                x: Some(920),
                y: Some(78),
                width: Some(30),
            })
        );
    }

    #[test]
    fn parses_shortcut_tokens() {
        assert_eq!(parse_ipc_message("new"), Some(UiCommand::NewTab { private: false }));
        assert_eq!(parse_ipc_message("tab:next"), Some(UiCommand::CycleTab { delta: 1 }));
        assert_eq!(parse_ipc_message("zoom:in"), Some(UiCommand::Zoom { action: "in".into() }));
        assert_eq!(parse_ipc_message("fullscreen"), Some(UiCommand::Fullscreen));
        assert_eq!(parse_ipc_message("devtools"), Some(UiCommand::DevTools));
        assert_eq!(parse_ipc_message("bookmark:del:42"), Some(UiCommand::DeleteBookmark { id: 42 }));
    }
}
