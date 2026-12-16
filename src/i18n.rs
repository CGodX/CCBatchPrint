//! 国际化（i18n）模块：支持 8 种 GitHub 高频语言，默认跟随系统，未知语言回退英文。

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Lang {
    ZhCn = 0,
    En = 1,
    ZhTw = 2,
    Ja = 3,
    Ko = 4,
    Es = 5,
    De = 6,
    Fr = 7,
}

impl Lang {
    pub const ALL: &'static [Lang] = &[
        Lang::ZhCn,
        Lang::En,
        Lang::ZhTw,
        Lang::Ja,
        Lang::Ko,
        Lang::Es,
        Lang::De,
        Lang::Fr,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Lang::ZhCn => "zh-CN",
            Lang::En => "en",
            Lang::ZhTw => "zh-TW",
            Lang::Ja => "ja",
            Lang::Ko => "ko",
            Lang::Es => "es",
            Lang::De => "de",
            Lang::Fr => "fr",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Lang::ZhCn => "简体中文",
            Lang::En => "English",
            Lang::ZhTw => "繁體中文",
            Lang::Ja => "日本語",
            Lang::Ko => "한국어",
            Lang::Es => "Español",
            Lang::De => "Deutsch",
            Lang::Fr => "Français",
        }
    }

    /// 解析 BCP-47 语言标签（如 `zh-Hans-CN`, `zh-HK`, `en-US`, `ja-JP`）
    pub fn from_code(raw: &str) -> Option<Self> {
        let s = raw.trim().replace('_', "-").to_ascii_lowercase();
        if s.is_empty() || s == "auto" {
            return None;
        }
        if s == "zh-tw"
            || s == "zh-hk"
            || s == "zh-mo"
            || s.starts_with("zh-hant")
            || s.starts_with("zh-tw-")
            || s.starts_with("zh-hk-")
            || s.starts_with("zh-mo-")
        {
            return Some(Lang::ZhTw);
        }
        if s == "zh" || s.starts_with("zh-") {
            return Some(Lang::ZhCn);
        }
        if s == "en" || s.starts_with("en-") {
            return Some(Lang::En);
        }
        if s == "ja" || s.starts_with("ja-") {
            return Some(Lang::Ja);
        }
        if s == "ko" || s.starts_with("ko-") {
            return Some(Lang::Ko);
        }
        if s == "es" || s.starts_with("es-") {
            return Some(Lang::Es);
        }
        if s == "de" || s.starts_with("de-") {
            return Some(Lang::De);
        }
        if s == "fr" || s.starts_with("fr-") {
            return Some(Lang::Fr);
        }
        None
    }

    fn from_u8(v: u8) -> Self {
        Self::ALL.get(v as usize).copied().unwrap_or(Lang::En)
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(Lang::En as u8);
static DICTS: OnceLock<Vec<HashMap<String, String>>> = OnceLock::new();

fn load_dict(src: &str) -> HashMap<String, String> {
    toml::from_str::<HashMap<String, String>>(src).expect("embedded locale TOML must be valid")
}

fn dicts() -> &'static [HashMap<String, String>] {
    DICTS.get_or_init(|| {
        vec![
            load_dict(include_str!("../locales/zh-CN.toml")),
            load_dict(include_str!("../locales/en.toml")),
            load_dict(include_str!("../locales/zh-TW.toml")),
            load_dict(include_str!("../locales/ja.toml")),
            load_dict(include_str!("../locales/ko.toml")),
            load_dict(include_str!("../locales/es.toml")),
            load_dict(include_str!("../locales/de.toml")),
            load_dict(include_str!("../locales/fr.toml")),
        ]
    })
}

/// 探测操作系统语言，不支持时回退英文
pub fn detect_system_lang() -> Lang {
    #[cfg(windows)]
    {
        use windows::Win32::Globalization::GetUserDefaultLocaleName;
        let mut buf = [0u16; 85];
        let len = unsafe { GetUserDefaultLocaleName(&mut buf) };
        if len > 1 {
            let tag = String::from_utf16_lossy(&buf[..(len as usize - 1)]);
            if let Some(lang) = Lang::from_code(&tag) {
                return lang;
            }
        }
    }
    #[cfg(not(windows))]
    {
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(val) = std::env::var(key) {
                let tag = val.split('.').next().unwrap_or(&val);
                if let Some(lang) = Lang::from_code(tag) {
                    return lang;
                }
            }
        }
    }
    Lang::En
}

/// 根据配置偏好（`None` 表示跟随系统）初始化当前语言
pub fn init(pref: Option<&str>) -> Lang {
    let lang = pref.and_then(Lang::from_code).unwrap_or_else(detect_system_lang);
    CURRENT.store(lang as u8, Ordering::Relaxed);
    lang
}

pub fn current() -> Lang {
    Lang::from_u8(CURRENT.load(Ordering::Relaxed))
}

pub fn t_for(lang: Lang, key: &str) -> &'static str {
    let all = dicts();
    if let Some(v) = all[lang as usize].get(key) {
        return v.as_str();
    }
    if let Some(v) = all[Lang::En as usize].get(key) {
        return v.as_str();
    }
    if let Some(v) = all[Lang::ZhCn as usize].get(key) {
        return v.as_str();
    }
    ""
}

pub fn t(key: &str) -> &'static str {
    t_for(current(), key)
}

pub fn tf(key: &str, args: &[(&str, &str)]) -> String {
    let mut s = t(key).to_string();
    for (k, v) in args {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

/// 顶部语言下拉菜单项：索引 0 为“跟随系统”，其余按 `Lang::ALL` 顺序
pub fn dropdown_labels() -> Vec<String> {
    let mut out = Vec::with_capacity(Lang::ALL.len() + 1);
    out.push(t("lang_follow_system").to_string());
    for l in Lang::ALL {
        out.push(l.native_name().to_string());
    }
    out
}

pub fn pref_to_index(pref: Option<&str>) -> i32 {
    match pref.and_then(Lang::from_code) {
        None => 0,
        Some(l) => (l as i32) + 1,
    }
}

pub fn index_to_pref(idx: i32) -> Option<String> {
    if idx <= 0 {
        None
    } else {
        Lang::ALL.get((idx - 1) as usize).map(|l| l.code().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn placeholders(s: &str) -> BTreeSet<String> {
        let mut set = BTreeSet::new();
        let bytes = s.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'{' {
                if let Some(end) = s[i + 1..].find('}') {
                    set.insert(s[i + 1..i + 1 + end].to_string());
                    i += end + 2;
                    continue;
                }
            }
            i += 1;
        }
        set
    }

    #[test]
    fn locale_parsing() {
        assert_eq!(Lang::from_code("zh-CN"), Some(Lang::ZhCn));
        assert_eq!(Lang::from_code("zh-Hans-SG"), Some(Lang::ZhCn));
        assert_eq!(Lang::from_code("zh-TW"), Some(Lang::ZhTw));
        assert_eq!(Lang::from_code("zh-HK"), Some(Lang::ZhTw));
        assert_eq!(Lang::from_code("zh-Hant"), Some(Lang::ZhTw));
        assert_eq!(Lang::from_code("en-US"), Some(Lang::En));
        assert_eq!(Lang::from_code("ja-JP"), Some(Lang::Ja));
        assert_eq!(Lang::from_code("ko-KR"), Some(Lang::Ko));
        assert_eq!(Lang::from_code("es-MX"), Some(Lang::Es));
        assert_eq!(Lang::from_code("de-DE"), Some(Lang::De));
        assert_eq!(Lang::from_code("fr-CA"), Some(Lang::Fr));
        assert_eq!(Lang::from_code("pt-BR"), None);
        assert_eq!(Lang::from_code("auto"), None);
    }

    #[test]
    fn all_dictionaries_complete_and_placeholders_match() {
        let all = dicts();
        let base = &all[Lang::ZhCn as usize];
        let base_keys: BTreeSet<&String> = base.keys().collect();
        assert!(!base_keys.is_empty());

        for lang in Lang::ALL {
            let map = &all[*lang as usize];
            let keys: BTreeSet<&String> = map.keys().collect();
            let missing: Vec<_> = base_keys.difference(&keys).collect();
            let extra: Vec<_> = keys.difference(&base_keys).collect();
            assert!(
                missing.is_empty() && extra.is_empty(),
                "locale {} key mismatch: missing={missing:?}, extra={extra:?}",
                lang.code()
            );
            for (k, base_val) in base {
                let val = &map[k];
                assert_eq!(
                    placeholders(base_val),
                    placeholders(val),
                    "locale {} key {} placeholder mismatch: base={base_val:?}, val={val:?}",
                    lang.code(),
                    k
                );
            }
        }
    }
}
