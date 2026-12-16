//! 持久化配置：%APPDATA%\CCBatchPrint\config.toml

use crate::model::{PrintSettings, SortKey};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 上次使用的打印机
    pub printer: Option<String>,
    /// 扫描文件夹时包含子目录
    pub recursive: bool,
    /// 新加入文件的默认打印设置
    pub defaults: PrintSettings,
    /// 列表排序
    pub sort: SortKey,
    pub sort_desc: bool,
    /// 安装版首次启动时是否已自动注册过右键菜单（用户移除后不再自动注册）
    pub menu_auto_done: bool,
    /// 界面语言偏好（None = 跟随系统，Some("zh-CN" | "en" | "zh-TW" | "ja" | "ko" | "es" | "de" | "fr")）
    pub language: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            printer: None,
            recursive: true,
            defaults: PrintSettings::default(),
            sort: SortKey::Manual,
            sort_desc: false,
            menu_auto_done: false,
            language: None,
        }
    }
}

fn path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "CCBatchPrint").map(|d| d.config_dir().join("config.toml"))
}

impl Config {
    pub fn load() -> Self {
        path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(s) = toml::to_string_pretty(self) {
            let _ = std::fs::write(p, s);
        }
    }
}
