# FreeInk 1.12.1

[Tiếng Việt](#tiếng-việt) · [All versions](https://huythedev.com/freeink/changelog.html) · [Upgrade guide](https://huythedev.com/freeink/upgrade.html)

## Faster on pages full of ink

FreeInk now draws a page with all cores of your processor. Measured on an Apple M5 with 1,600 strokes on the page:

- Switching to the note takes 70 ms instead of 212 ms.
- Letting go of a selection takes 14 ms instead of 38 ms, and undo 9 ms instead of 17 ms.
- After zooming, the page is sharp again in half the time.

Your ink looks the same, and notes and files do not change.

## New: measurements of all versions

The [Performance page](https://huythedev.com/freeink/performance.html) compares FreeInk from 0.2.0 to today: start, memory, pen, eraser, library, PDF and Word. It also shows what got slower.

Good to know: FreeInk 1.10.0 and older show texts in the usual font. Highlights look the same there. If you come from 1.7.0 or older, install 1.12.1 on every computer you use: versions before 1.8.0 show Word notes as blank pages, and PDF pages without the added room.

## Which download?

| Your setup | What to do |
| --- | --- |
| New on Windows 10/11 x64 | Install `FreeInk-1.12.1-setup.exe`. |
| Windows, without installing | Open `FreeInk-1.12.1-rust-windows-x64.exe` directly. |
| FreeInk 1.0.1 or older on Windows | Choose **Updates → Download update → Restart to update** in the old app to copy your notes. |
| Old Windows MSI installation | Close FreeInk and install `FreeInk-1.4.0-x64.msi`. It then updates itself. |
| Apple silicon Mac | Back up any old notes, install `FreeInk-1.12.1-rust-macos-arm64.pkg` and open your backup. |
| Intel Mac | Use the [1.0.1 universal build](https://github.com/huythedev/freeink/releases/tag/v1.0.1). |
| Native 1.0.2 or newer | Check **••• → Updates** or wait for the automatic update. |

The files are unsigned, so you may see a first-launch warning. FreeInk cannot open PDFs over 300 MB. PDF text export does not support emoji.

## Tiếng Việt

**Nhanh hơn trên trang dày nét**

FreeInk giờ vẽ trang bằng mọi nhân của CPU. Đo trên Apple M5 với trang có 1.600 nét:

- Chuyển sang ghi chú đó mất 70 ms thay vì 212 ms.
- Thả phần đã chọn mất 14 ms thay vì 38 ms, hoàn tác 9 ms thay vì 17 ms.
- Sau khi phóng to, trang nét trở lại nhanh gấp đôi.

Nét viết trông vẫn như cũ, ghi chú và tệp không thay đổi.

**Mới: số đo của mọi phiên bản**

[Trang Hiệu năng](https://huythedev.com/freeink/performance.html?lang=vi) so sánh FreeInk từ 0.2.0 đến nay: mở app, bộ nhớ, bút, tẩy, thư viện, PDF và Word. Phần nào chậm đi cũng có ở đó.

Cần biết: FreeInk 1.10.0 trở về trước hiện chữ bằng phông thường. Phần đánh dấu thì vẫn hiện đúng. Nếu bạn đang dùng 1.7.0 trở về trước, hãy cài 1.12.1 trên mọi máy bạn dùng: các bản trước 1.8.0 hiện ghi chú Word thành trang trắng, và hiện trang PDF mà không có chỗ trống đã thêm.

[Tải FreeInk](https://huythedev.com/freeink/?lang=vi#download) · [Chuyển ghi chú từ bản cũ](https://huythedev.com/freeink/upgrade.html?lang=vi) · [Hướng dẫn sử dụng](https://huythedev.com/freeink/guide.html?lang=vi)

Các tệp hiện chưa ký số. FreeInk chưa mở được PDF lớn hơn 300 MB. Xuất chữ sang PDF chưa hỗ trợ emoji.
