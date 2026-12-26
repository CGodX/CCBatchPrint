//! 数据模型：打印设置与文件任务。

use crate::i18n::{t, tf};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

macro_rules! indexed_enum {
    ($name:ident { $($variant:ident => $label:expr),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $name { $($variant),+ }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            pub fn index(self) -> i32 {
                Self::ALL.iter().position(|v| *v == self).unwrap_or(0) as i32
            }
            pub fn from_index(i: i32) -> Self {
                Self::ALL.get(i.max(0) as usize).copied().unwrap_or(Self::ALL[0])
            }
            pub fn label(self) -> &'static str {
                match self { $($name::$variant => $label),+ }
            }
            pub fn labels() -> Vec<&'static str> {
                Self::ALL.iter().map(|v| v.label()).collect()
            }
        }
        impl Default for $name {
            fn default() -> Self { Self::ALL[0] }
        }
    };
}

indexed_enum!(Orientation {
    Auto => t("orient_auto"),
    Portrait => t("orient_portrait"),
    Landscape => t("orient_landscape"),
});

indexed_enum!(ColorMode {
    Color => t("color_color"),
    Mono => t("color_mono"),
});

indexed_enum!(Paper {
    PrinterDefault => t("paper_default"),
    A4 => "A4",
    A3 => "A3",
    A5 => "A5",
    Letter => "Letter",
});

indexed_enum!(Duplex {
    Simplex => t("duplex_simplex"),
    LongEdge => t("duplex_long_edge"),
    ShortEdge => t("duplex_short_edge"),
});

indexed_enum!(Fit {
    Fit => t("fit_fit"),
    Fill => t("fit_fill"),
    Actual => t("fit_actual"),
});

indexed_enum!(Nup {
    One => t("nup_1"),
    Two => t("nup_2"),
    Four => t("nup_4"),
    Six => t("nup_6"),
    Nine => t("nup_9"),
});

impl Nup {
    /// 可选的（行, 列）布局
    pub fn grids(self) -> &'static [(usize, usize)] {
        match self {
            Nup::One => &[(1, 1)],
            Nup::Two => &[(1, 2), (2, 1)],
            Nup::Four => &[(2, 2)],
            Nup::Six => &[(2, 3), (3, 2)],
            Nup::Nine => &[(3, 3)],
        }
    }
}

indexed_enum!(SortKey {
    Manual => t("sort_manual"),
    Name => t("sort_name"),
    Modified => t("sort_modified"),
    Kind => t("sort_kind"),
    Size => t("sort_size"),
    Pages => t("sort_pages"),
});

/// 纸张方向（具体到某一页，已解析掉“自动”）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PageOrient {
    Portrait,
    Landscape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrintSettings {
    pub orientation: Orientation,
    pub color: ColorMode,
    pub paper: Paper,
    pub duplex: Duplex,
    pub fit: Fit,
    pub copies: u32,
    pub nup: Nup,
}

impl Default for PrintSettings {
    fn default() -> Self {
        Self {
            orientation: Orientation::Auto,
            color: ColorMode::Color,
            paper: Paper::PrinterDefault,
            duplex: Duplex::Simplex,
            fit: Fit::Fit,
            copies: 1,
            nup: Nup::One,
        }
    }
}

impl PrintSettings {
    /// 解析某页的实际方向。`content_landscape` 为内容本身是否宽大于高。
    pub fn resolve_orient(&self, content_landscape: bool) -> PageOrient {
        match self.orientation {
            Orientation::Portrait => PageOrient::Portrait,
            Orientation::Landscape => PageOrient::Landscape,
            Orientation::Auto => {
                if content_landscape {
                    PageOrient::Landscape
                } else {
                    PageOrient::Portrait
                }
            }
        }
    }

    pub fn summary(&self) -> String {
        let mut s = String::new();
        if self.nup != Nup::One {
            s.push_str(&format!("{}·", self.nup.label()));
        }
        s.push_str(&format!("{}·{}", self.orientation.label(), self.color.label()));
        if self.paper != Paper::PrinterDefault {
            s.push('·');
            s.push_str(self.paper.label());
        }
        if self.duplex != Duplex::Simplex {
            s.push('·');
            s.push_str(t("duplex_short"));
        }
        if self.fit != Fit::Fit && self.nup == Nup::One {
            s.push('·');
            s.push_str(self.fit.label());
        }
        if self.copies > 1 {
            s.push_str(&format!("·×{}", self.copies));
        }
        s
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Pdf,
    Image,
    Text,
    Office,
}

impl FileKind {
    pub fn from_path(p: &std::path::Path) -> Option<Self> {
        let ext = p.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "pdf" => Some(Self::Pdf),
            "jpg" | "jpeg" | "png" | "bmp" | "gif" | "tif" | "tiff" | "webp" => Some(Self::Image),
            "txt" | "log" | "csv" | "md" | "ini" | "json" | "xml" => Some(Self::Text),
            e if crate::office::app_for_ext(e).is_some() => Some(Self::Office),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Image => t("kind_image"),
            Self::Text => t("kind_text"),
            Self::Office => "Office",
        }
    }
    pub fn kind_id(self) -> i32 {
        match self {
            Self::Pdf => 0,
            Self::Image => 1,
            Self::Office => 2,
            Self::Text => 3,
        }
    }
    /// 是否有“页”的概念（可设置页码范围）
    pub fn paged(self) -> bool {
        !matches!(self, Self::Image)
    }
    /// 右键菜单 / 打开对话框支持的扩展名
    pub const EXTENSIONS: &'static [&'static str] = &[
        "pdf", "jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff", "webp", "txt", "log", "csv", "md", "doc", "docx", "rtf",
        "odt", "wps", "xls", "xlsx", "xlsm", "ods", "et", "ppt", "pptx", "pps", "ppsx", "odp", "dps",
    ];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobStatus {
    Pending,
    Printing,
    Done,
    Failed(String),
}

impl JobStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Pending => t("status_pending").into(),
            Self::Printing => t("status_printing").into(),
            Self::Done => t("status_done").into(),
            Self::Failed(e) => tf("status_failed", &[("err", e)]),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Job {
    pub id: u64,
    pub path: PathBuf,
    pub kind: FileKind,
    /// Office 文件转换后的 PDF（缓存）
    pub pdf: Option<PathBuf>,
    pub pages: Option<usize>,
    pub error: Option<String>,
    pub settings: PrintSettings,
    /// 拼版组编号：None = 独立文件；Some(g) = 与同组文件连续拼版
    pub group: Option<u32>,
    pub before_group: Option<PrintSettings>,
    /// 页码范围，空 = 全部
    pub page_range: String,
    pub columns: u8,
    pub cuts:crate::columns::Cuts,
    pub selected: bool,
    pub status: JobStatus,
    pub modified: std::time::SystemTime,
    pub size: u64,
}

impl Job {
    pub fn paged(&self)->bool {self.kind.paged() || self.columns>1}

    /// 用于渲染的文档：Office 取转换后的 PDF；尚未就绪返回 None
    pub fn doc_ref(&self) -> Option<(PathBuf, FileKind)> {
        if self.error.is_some() {
            return None;
        }
        match self.kind {
            FileKind::Office => self.pdf.clone().map(|p| (p, FileKind::Pdf)),
            k => Some((self.path.clone(), k)),
        }
    }
}
