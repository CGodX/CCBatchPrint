// Windows OLE transfer. Both clipboard and drop objects are consumed on the UI STA.
#define UNICODE
#define NOMINMAX
#include <windows.h>
#include <shlobj.h>
#include <wrl/client.h>
#include <cstring>
#include <string>
#include <vector>

using Microsoft::WRL::ComPtr;
// The virtual file and its IDataObject are only valid for the duration of send().
struct Attachment {
    IDataObject* object;
    const FILEDESCRIPTORW* info;
};
using Receive = void (*)(const wchar_t*, size_t, Attachment*, int);
static CLIPFORMAT descriptors() {
    static auto id = CLIPFORMAT(RegisterClipboardFormatW(CFSTR_FILEDESCRIPTORW));
    return id;
}
static FORMATETC format(CLIPFORMAT id) {
    return {id, nullptr, DVASPECT_CONTENT, -1, TYMED_HGLOBAL};
}

struct Medium {
    STGMEDIUM value{};
    void* bytes = nullptr;
    ~Medium() {
        if (bytes) GlobalUnlock(value.hGlobal);
        if (value.tymed) ReleaseStgMedium(&value);
    }
    bool load(IDataObject* obj, FORMATETC fmt) {
        return SUCCEEDED(obj->GetData(&fmt, &value)) && value.tymed == TYMED_HGLOBAL
            && (bytes = GlobalLock(value.hGlobal)) != nullptr;
    }
};

static void receive(IDataObject* obj, Receive send) {
    Medium files;
    if (files.load(obj, format(CF_HDROP))) {
        auto drop = HDROP(files.value.hGlobal);
        UINT count = DragQueryFileW(drop, 0xffffffff, nullptr, 0);
        for (UINT i = 0; i < count; ++i) {
            std::vector<wchar_t> path(DragQueryFileW(drop, i, nullptr, 0) + 1);
            auto n = DragQueryFileW(drop, i, path.data(), UINT(path.size()));
            if (n) send(path.data(), n, nullptr, -1);
        }
        if (count) return;
    }
    Medium group;
    if (group.load(obj, format(descriptors()))) {
        auto data = static_cast<FILEGROUPDESCRIPTORW*>(group.bytes);
        auto size = GlobalSize(group.value.hGlobal);
        constexpr auto header = offsetof(FILEGROUPDESCRIPTORW, fgd);
        if (size < header || data->cItems > (size - header) / sizeof(FILEDESCRIPTORW)) return;
        for (UINT i = 0; i < data->cItems; ++i) {
            const auto& item = data->fgd[i];
            if ((item.dwFlags & FD_ATTRIBUTES) && (item.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)) continue;
            Attachment attachment{obj, &item};
            send(item.cFileName, wcsnlen(item.cFileName, MAX_PATH), &attachment, i);
        }
        return;
    }
    Medium text;
    if (text.load(obj, format(CF_UNICODETEXT))) {
        auto s = static_cast<const wchar_t*>(text.bytes);
        send(s, wcsnlen(s, GlobalSize(text.value.hGlobal) / sizeof(wchar_t)), nullptr, -2);
    }
}

struct StreamWork { IStream* token; DWORD maximum; bool known; };
static bool write_stream(IStream* stream, HANDLE file, DWORD maximum, bool known) {
    DWORD written = 0;
    BYTE buffer[65536];
    DWORD total = 0;
    while (true) {
        ULONG n = 0;
        auto result = stream->Read(buffer, sizeof(buffer), &n);
        if (FAILED(result) || n > sizeof(buffer) || n > maximum - total) return false;
        if (!n) break;
        if (!WriteFile(file, buffer, n, &written, nullptr) || written != n) return false;
        total += n;
        if (result == S_FALSE) break;
    }
    return known ? total == maximum : total != 0;
}

// Only the marshaled token crosses apartments.
extern "C" bool finish_stream(StreamWork* work, HANDLE file) {
    HRESULT init = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    bool ok = false;
    if (SUCCEEDED(init)) {
        IStream* stream = nullptr;
        if (SUCCEEDED(CoGetInterfaceAndReleaseStream(work->token, IID_PPV_ARGS(&stream)))) {
            ok = write_stream(stream, file, work->maximum, work->known);
            stream->Release();
        }
        CoUninitialize();
    }
    delete work;
    return ok;
}

// Caller owns the output handle. Reject truncated or oversized streams.
extern "C" bool copy_attachment(Attachment* attachment, int index, HANDLE file, StreamWork** queued) {
    constexpr DWORD limit = 512 * 1024 * 1024;
    const auto& info = *attachment->info;
    const bool known = (info.dwFlags & FD_FILESIZE) != 0;
    if (known && (info.nFileSizeHigh || info.nFileSizeLow > limit)) return false;
    const DWORD maximum = known ? info.nFileSizeLow : limit;
    auto fmt = format(CLIPFORMAT(RegisterClipboardFormatW(CFSTR_FILECONTENTS)));
    fmt.lindex = index;
    fmt.tymed = TYMED_ISTREAM | TYMED_HGLOBAL;
    Medium m;
    if (FAILED(attachment->object->GetData(&fmt, &m.value))) return false;
    DWORD written = 0;
    if (m.value.tymed == TYMED_HGLOBAL) {
        auto size = GlobalSize(m.value.hGlobal);
        auto n = known ? maximum : size;
        m.bytes = GlobalLock(m.value.hGlobal);
        return m.bytes && n <= size && n <= limit && WriteFile(file, m.bytes, DWORD(n), &written, nullptr) && written == n;
    }
    if (m.value.tymed != TYMED_ISTREAM || !m.value.pstm) return false;
    IStream* token = nullptr;
    if (SUCCEEDED(CoMarshalInterThreadInterfaceInStream(IID_IStream, m.value.pstm, &token))) {
        *queued = new StreamWork{token, maximum, known};
        return true;
    }
    return write_stream(m.value.pstm, file, maximum, known);
}

class Target final : public IDropTarget {
    LONG refs = 1;
    bool supported = false;
    Receive send;
public:
    explicit Target(Receive callback) : send(callback) {}
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID id, void** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (id != IID_IDropTarget && id != IID_IUnknown) return E_NOINTERFACE;
        *out = static_cast<IDropTarget*>(this);
        AddRef();
        return S_OK;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&refs); }
    ULONG STDMETHODCALLTYPE Release() override {
        auto n = InterlockedDecrement(&refs);
        if (!n) delete this;
        return n;
    }
    HRESULT STDMETHODCALLTYPE DragEnter(IDataObject* obj, DWORD, POINTL, DWORD* effect) override {
        supported = false;
        for (auto fmt : {format(CF_HDROP), format(descriptors()), format(CF_UNICODETEXT)}) {
            if (obj->QueryGetData(&fmt) == S_OK) { supported = true; break; }
        }
        return DragOver(0, {}, effect);
    }
    HRESULT STDMETHODCALLTYPE DragOver(DWORD, POINTL, DWORD* effect) override {
        *effect &= supported ? DROPEFFECT_COPY : DROPEFFECT_NONE;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE DragLeave() override { supported = false; return S_OK; }
    HRESULT STDMETHODCALLTYPE Drop(IDataObject* obj, DWORD, POINTL, DWORD* effect) override {
        DragOver(0, {}, effect);
        if (*effect) {
            receive(obj, send);
            send(nullptr, 0, nullptr, 0);
        }
        return DragLeave();
    }
};

extern "C" bool register_transfer(HWND hwnd, Receive send) {
    // Replace winit's path-only drop target after the native window is shown.
    RevokeDragDrop(hwnd);
    auto target = new Target(send);
    auto hr = RegisterDragDrop(hwnd, target);
    target->Release();
    return SUCCEEDED(hr);
}
// Copy bytes only while the clipboard is open. Windows converts CF_DIB / CF_DIBV5
// to CF_BITMAP on request. GetDIBits normalizes stride, orientation and bit depth.
using ReceiveImage = void (*)(const BYTE*, size_t, UINT, UINT);
static bool read_image(ReceiveImage send) {
    constexpr size_t limit = 256u * 1024 * 1024;
    if (IsClipboardFormatAvailable(CF_HDROP) || IsClipboardFormatAvailable(descriptors())) return false;
    for (auto name : {L"PNG", L"image/png"}) {
        UINT fmt = RegisterClipboardFormatW(name);
        if (!fmt || !IsClipboardFormatAvailable(fmt)) continue;
        auto h = GetClipboardData(fmt);
        auto n = h ? GlobalSize(h) : 0;
        if (n < 8 || n > limit) continue;
        auto bytes = static_cast<const BYTE*>(GlobalLock(h));
        if (!bytes) continue;
        bool valid = memcmp(bytes, "\x89PNG\r\n\x1a\n", 8) == 0;
        if (valid) send(bytes, n, 0, 0);
        GlobalUnlock(h);
        if (valid) return true;
    }
    auto bitmap = static_cast<HBITMAP>(GetClipboardData(CF_BITMAP));
    BITMAP desc{};
    if (!bitmap || !GetObjectW(bitmap, sizeof(desc), &desc)) return false;
    if (desc.bmWidth <= 0 || desc.bmHeight <= 0 ||
        static_cast<ULONGLONG>(desc.bmWidth) * desc.bmHeight > limit / 4) return false;
    BITMAPINFO info{};
    auto& header = info.bmiHeader;
    header.biSize = sizeof(header);
    header.biWidth = desc.bmWidth;
    header.biHeight = -desc.bmHeight;
    header.biPlanes = 1;
    header.biBitCount = 32;
    header.biCompression = BI_RGB;
    std::vector<BYTE> pixels(size_t(desc.bmWidth) * desc.bmHeight * 4);
    auto dc = GetDC(nullptr);
    if (!dc) return false;
    int rows = GetDIBits(dc, bitmap, 0, desc.bmHeight, pixels.data(), &info, DIB_RGB_COLORS);
    ReleaseDC(nullptr, dc);
    if (rows != desc.bmHeight) return false;
    send(pixels.data(), pixels.size(), desc.bmWidth, desc.bmHeight);
    return true;
}

extern "C" void paste_transfer(Receive send, ReceiveImage image) {
    if (OpenClipboard(nullptr)) {
        bool copied = read_image(image);
        CloseClipboard();
        if (copied) {
            send(nullptr, 0, nullptr, 0);
            return;
        }
    }
    ComPtr<IDataObject> obj;
    if (SUCCEEDED(OleGetClipboard(&obj)) && obj) receive(obj.Get(), send);
    send(nullptr, 0, nullptr, 0);
}
