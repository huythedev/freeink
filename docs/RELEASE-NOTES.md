# FreeInk 1.12.2

[Tiếng Việt](#tiếng-việt) · [All versions](https://huythedev.com/freeink/changelog.html) · [Upgrade guide](https://huythedev.com/freeink/upgrade.html)

## Faster eraser, undo and PDF export

Measured on an Apple M5, against 1.12.1:

| | 1.12.1 | 1.12.2 |
| --- | --- | --- |
| Lift the pixel eraser, 1,600 strokes on the page | 47 ms | 12 ms |
| Switch to that note | 70 ms | 32 ms |
| Undo there | 9 ms | 4 ms |
| Export 50 pages of ink to PDF | 1.3 s | 0.2 s |
| Open a `.freeink` file with 50 full pages | 285 ms | 157 ms |

- Pencil, highlighter and erased ink are now drawn on all cores of the processor, as the pen was before.
- The page you look at shows first. The next one is drawn right after it.
- PDFs with much ink are about 17% smaller and look the same.

Notes and files do not change. The [Performance page](https://huythedev.com/freeink/performance.html) compares all versions, and also shows what got slower.

Good to know: FreeInk 1.10.0 and older show texts in the usual font. Highlights look the same there. If you come from 1.7.0 or older, install 1.12.2 on every computer you use: versions before 1.8.0 show Word notes as blank pages, and PDF pages without the added room.

## Which download?

| Your setup | What to do |
| --- | --- |
| New on Windows 10/11 x64 | Install `FreeInk-1.12.2-setup.exe`. |
| Windows, without installing | Open `FreeInk-1.12.2-rust-windows-x64.exe` directly. |
| FreeInk 1.0.1 or older on Windows | Choose **Updates → Download update → Restart to update** in the old app to copy your notes. |
| Old Windows MSI installation | Close FreeInk and install `FreeInk-1.4.0-x64.msi`. It then updates itself. |
| Apple silicon Mac | Back up any old notes, install `FreeInk-1.12.2-rust-macos-arm64.pkg` and open your backup. |
| Intel Mac | Use the [1.0.1 universal build](https://github.com/huythedev/freeink/releases/tag/v1.0.1). |
| Native 1.0.2 or newer | Check **••• → Updates** or wait for the automatic update. |

The files are unsigned, so you may see a first-launch warning. FreeInk cannot open PDFs over 300 MB. PDF text export does not support emoji.

## Tiếng Việt

**Tẩy, hoàn tác và xuất PDF nhanh hơn**

Đo trên Apple M5, so với 1.12.1:

| | 1.12.1 | 1.12.2 |
| --- | --- | --- |
| Nhấc tẩy từng phần, trang có 1.600 nét | 47 ms | 12 ms |
| Chuyển sang ghi chú đó | 70 ms | 32 ms |
| Hoàn tác ở đó | 9 ms | 4 ms |
| Xuất 50 trang nét viết ra PDF | 1,3 s | 0,2 s |
| Mở tệp `.freeink` có 50 trang đầy nét | 285 ms | 157 ms |

- Bút chì, bút đánh dấu và nét đã tẩy giờ cũng được vẽ bằng mọi nhân của CPU, như bút mực trước đó.
- Trang bạn đang xem hiện ra trước, trang kế được vẽ ngay sau đó.
- PDF có nhiều nét viết nhẹ hơn khoảng 17%, nhìn vẫn như cũ.

Ghi chú và tệp không thay đổi. [Trang Hiệu năng](https://huythedev.com/freeink/performance.html?lang=vi) so sánh mọi phiên bản, có cả phần chậm đi.

Cần biết: FreeInk 1.10.0 trở về trước hiện chữ bằng phông thường. Phần đánh dấu thì vẫn hiện đúng. Nếu bạn đang dùng 1.7.0 trở về trước, hãy cài 1.12.2 trên mọi máy bạn dùng: các bản trước 1.8.0 hiện ghi chú Word thành trang trắng, và hiện trang PDF mà không có chỗ trống đã thêm.

[Tải FreeInk](https://huythedev.com/freeink/?lang=vi#download) · [Chuyển ghi chú từ bản cũ](https://huythedev.com/freeink/upgrade.html?lang=vi) · [Hướng dẫn sử dụng](https://huythedev.com/freeink/guide.html?lang=vi)

Các tệp hiện chưa ký số. FreeInk chưa mở được PDF lớn hơn 300 MB. Xuất chữ sang PDF chưa hỗ trợ emoji.
