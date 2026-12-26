//! Windows file transfers. The native side borrows all pointers for one synchronous callback.
use crate::{app::AppWindow, model::FileKind};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::ComponentHandle;
use std::{
    cell::{Cell, RefCell},
    ffi::{OsString, c_void},
    fs::File,
    os::windows::{ffi::OsStringExt, io::AsRawHandle},
    path::{Component, Path, PathBuf},
    rc::Rc,
    time::Duration,
};

type Receive = unsafe extern "C" fn(*const u16, usize, *mut c_void, i32);

unsafe extern "C" {
    fn register_transfer(hwnd: isize, callback: Receive) -> bool;
    fn paste_transfer(callback: Receive, image: unsafe extern "C" fn(*const u8, usize, u32, u32));
    fn copy_attachment(object: *mut c_void, index: i32, file: *mut c_void, queued: *mut *mut c_void) -> bool;
    fn finish_stream(work: *mut c_void, file: *mut c_void) -> bool;
}

unsafe extern "system" {
    fn OleInitialize(reserved: *mut c_void) -> i32;
    fn OleUninitialize();
    fn RevokeDragDrop(hwnd: isize) -> i32;
}

#[derive(Default)]
struct Batch {
    paths: Vec<PathBuf>,
    failed: usize,
    image: Option<Screenshot>,
    streams: Vec<(usize, File, PathBuf)>,
}

thread_local! {
    static PENDING:Cell<usize>=const {Cell::new(0)};
    static BATCH: RefCell<Batch> = RefCell::default();
    static WINDOW: RefCell<Option<slint::Weak<AppWindow>>> = const { RefCell::new(None) };
    static CACHE: RefCell<Vec<tempfile::TempDir>> = const { RefCell::new(Vec::new()) };
}

pub struct Transfers {
    initialized: bool,
    hwnd: Cell<isize>,
    timer: slint::Timer,
}

impl Transfers {
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            initialized: unsafe { OleInitialize(std::ptr::null_mut()) >= 0 },
            hwnd: Cell::new(0),
            timer: slint::Timer::default(),
        })
    }

    pub fn attach(self: &Rc<Self>, ui: &AppWindow) {
        WINDOW.set(Some(ui.as_weak()));
        ui.on_paste_files(|| unsafe { paste_transfer(receive, receive_image) });
        // winit creates the HWND when the event loop resumes, after show() returns.
        let weak = ui.as_weak();
        let target = Rc::downgrade(self);
        let mut attempts = 0;
        self.timer.start(slint::TimerMode::Repeated, Duration::from_millis(50), move || {
            let Some(target) = target.upgrade() else {
                return;
            };
            let Some(ui) = weak.upgrade() else {
                return target.timer.stop();
            };
            attempts += 1;
            let native = ui.window().window_handle();
            if let Ok(handle) = native.window_handle()
                && let RawWindowHandle::Win32(win) = handle.as_raw()
                && unsafe { register_transfer(win.hwnd.get(), receive) }
            {
                target.hwnd.set(win.hwnd.get());
            } else if attempts < 40 {
                return;
            } else {
                ui.set_status_text(crate::i18n::t("status_drag_disabled").into());
            }
            target.timer.stop();
        });
    }
}

impl Drop for Transfers {
    fn drop(&mut self) {
        WINDOW.set(None);
        CACHE.with_borrow_mut(Vec::clear);
        unsafe {
            if self.hwnd.get() != 0 {
                RevokeDragDrop(self.hwnd.get());
            }
            if self.initialized {
                OleUninitialize();
            }
        }
    }
}

fn text_paths(text: &str) -> impl Iterator<Item = PathBuf> + '_ {
    text.lines().map(|s| PathBuf::from(s.trim().trim_matches('"'))).filter(|p| p.is_absolute())
}

fn valid_attachment(name: &Path) -> bool {
    let mut parts = name.components();
    matches!(parts.next(), Some(Component::Normal(_)))
        && parts.next().is_none()
        && !name.to_string_lossy().contains([':', '/', '\\'])
        && FileKind::from_path(name).is_some()
}

fn save_attachment(name: &Path, obj: *mut c_void, index: i32) -> Option<PathBuf> {
    if !valid_attachment(name) {
        return None;
    }
    let dir = tempfile::Builder::new().prefix("CCBatchPrint-").tempdir().ok()?;
    let path = dir.path().join(name);
    let file = File::create_new(&path).ok()?;
    let mut queued = std::ptr::null_mut();
    if !unsafe { copy_attachment(obj, index, file.as_raw_handle(), &mut queued) } {
        return None;
    }
    if !queued.is_null() {
        BATCH.with_borrow_mut(|b| b.streams.push((queued as usize, file, path.clone())));
    }
    CACHE.with_borrow_mut(|cache| cache.push(dir));
    Some(path)
}

struct Screenshot {
    bytes: Vec<u8>,
    width: u32,
    height: u32,
}

impl Screenshot {
    fn save(mut self, path: &Path) -> anyhow::Result<()> {
        if self.width == 0 {
            // Preserve the original PNG (including alpha) without recompressing.
            std::fs::write(path, self.bytes)?;
            image::image_dimensions(path)?;
        } else {
            for px in self.bytes.chunks_exact_mut(4) {
                px.swap(0, 2);
                px[3] = 255; // BI_RGB's fourth byte is reserved.
            }
            let img =
                image::RgbaImage::from_raw(self.width, self.height, self.bytes).ok_or_else(|| anyhow::anyhow!("截图尺寸无效"))?;
            img.save(path)?;
        }
        Ok(())
    }
}

unsafe extern "C" fn receive_image(data: *const u8, len: usize, width: u32, height: u32) {
    let bytes = unsafe { std::slice::from_raw_parts(data, len) }.to_vec();
    BATCH.with_borrow_mut(|b| b.image = Some(Screenshot { bytes, width, height }));
}

unsafe extern "C" fn receive(data: *const u16, len: usize, obj: *mut c_void, index: i32) {
    if data.is_null() {
        let mut batch = BATCH.take();
        let Some(w) = WINDOW.with_borrow(Clone::clone) else { return };
        if batch.streams.is_empty() && batch.image.is_none() {
            let _ = w.upgrade_in_event_loop(move |ui| crate::app::import_transfer(&ui, batch.paths, batch.failed));
        } else {
            PENDING.set(PENDING.get() + 1);
            if let Some(ui) = w.upgrade() {
                ui.set_transferring(true);
                ui.set_status_text(if batch.image.is_some() {
                    crate::i18n::t("split_clip_read").into()
                } else {
                    crate::i18n::t("status_reading_attachments").into()
                });
            }
            std::thread::spawn(move || {
                let mut saved = None;
                if let Some(image) = batch.image {
                    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
                    let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if let Ok(dir) = tempfile::Builder::new().prefix("CCBatchPrint-").tempdir() {
                        let path = dir.path().join(format!("剪贴板截图 {seq:02}.png"));
                        if image.save(&path).is_ok() {
                            batch.paths.push(path);
                            saved = Some(dir);
                        }
                    }
                    if saved.is_none() {
                        batch.failed += 1;
                    }
                }
                for (token, file, path) in batch.streams {
                    if !unsafe { finish_stream(token as *mut c_void, file.as_raw_handle()) } {
                        batch.failed += 1;
                        batch.paths.retain(|p| p != &path);
                    }
                }
                let _ = w.upgrade_in_event_loop(move |ui| {
                    if let Some(dir) = saved {
                        CACHE.with_borrow_mut(|dirs| dirs.push(dir));
                    }
                    PENDING.set(PENDING.get() - 1);
                    ui.set_transferring(pending());
                    crate::app::import_transfer(&ui, batch.paths, batch.failed);
                });
            });
        }
        return;
    }
    let name = OsString::from_wide(unsafe { std::slice::from_raw_parts(data, len) });
    match index {
        -2 => BATCH.with_borrow_mut(|b| b.paths.extend(text_paths(&name.to_string_lossy()))),
        -1 => BATCH.with_borrow_mut(|b| b.paths.push(name.into())),
        _ => {
            let saved = save_attachment(Path::new(&name), obj, index);
            BATCH.with_borrow_mut(|b| match saved {
                Some(path) => b.paths.push(path),
                None => b.failed += 1,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_bitmap_is_opaque_and_png_preserves_alpha() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("screen.png");
        Screenshot { bytes: vec![7, 21, 53, 0], width: 1, height: 1 }.save(&path).unwrap();
        assert_eq!(image::open(&path).unwrap().to_rgba8().as_raw(), &[53, 21, 7, 255]);
        image::RgbaImage::from_pixel(1, 1, image::Rgba([5, 4, 3, 2])).save(&path).unwrap();
        Screenshot { bytes: std::fs::read(&path).unwrap(), width: 0, height: 0 }.save(&path).unwrap();
        assert_eq!(image::open(&path).unwrap().to_rgba8().as_raw(), &[5, 4, 3, 2]);
    }

    #[test]
    fn accepts_quoted_paths_and_ignores_chat_text() {
        let paths = text_paths("\"C:\\my file.pdf\"\r\nhello\nD:\\资料").collect::<Vec<_>>();
        assert_eq!(paths, [PathBuf::from(r"C:\my file.pdf"), PathBuf::from(r"D:\资料")]);
    }

    #[test]
    fn attachments_must_be_single_supported_names() {
        assert!(valid_attachment(Path::new("发票.pdf")));
        for name in [r"..\a.pdf", r"C:\a.pdf", "dir/a.pdf", "a:stream.pdf", "a.exe"] {
            assert!(!valid_attachment(Path::new(name)));
        }
    }
}

pub(crate) fn is_attachment(path: &Path) -> bool {
    CACHE.with_borrow(|dirs| dirs.iter().any(|d| path.parent() == Some(d.path())))
}

pub(crate) fn pending() -> bool {
    PENDING.get() != 0
}
