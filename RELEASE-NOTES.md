# FreeInk 1.1.1

[Tiếng Việt](#tiếng-việt) · [All versions](https://huythedev.com/freeink/changelog.html) · [Upgrade guide](https://huythedev.com/freeink/upgrade.html)

## What’s new

- **Print** from **Save → Print** or press `Ctrl + P` (`Cmd + P` on Mac). Pages fit the paper and landscape pages rotate automatically.
- **Choose a theme** in the **•••** menu or at the bottom left. Pick light, dark or the system setting.
- **Select and duplicate** with `Ctrl + A` and `Ctrl + D`. You can also duplicate from the selection toolbar.

## Fixes

- Cutting through a stroke with the pixel eraser leaves separate pieces. Select or erase each piece independently, even in older notes.
- Fast eraser swipes catch the strokes between samples. A tap removes one object. The lasso now catches ruler lines.
- Editing text no longer shows a second copy underneath.
- Clearing or rearranging an older note preserves its PDF background. Reopening a linked file loads external changes when there are no pending local edits.
- A failed Windows print job no longer blocks the next one.

## Which download?

| Your setup | What to do |
| --- | --- |
| New on Windows 10/11 x64 | Open `FreeInk-1.1.1-rust-windows-x64.exe` directly. |
| FreeInk 1.0.1 or older on Windows | Choose **Updates → Download update → Restart to update** in the old app to copy your notes. |
| Old Windows MSI installation | Close FreeInk and install `FreeInk-1.1.1-x64.msi`. |
| Apple silicon Mac | Back up any old notes, install `FreeInk-1.1.1-rust-macos-arm64.pkg` and open your backup. |
| Intel Mac | Use the [1.0.1 universal build](https://github.com/huythedev/freeink/releases/tag/v1.0.1). |
| Native 1.0.2 or 1.1.0 | Check **••• → Updates** or wait for the automatic update. |

The files are unsigned, so you may see a first-launch warning. FreeInk cannot open password-protected PDFs or PDFs over 300 MB. Word import omits pictures and complex layouts. PDF text export does not support emoji.

## Tiếng Việt

- **In ghi chú** từ **Lưu → In** hoặc nhấn `Ctrl + P` (`Cmd + P` trên Mac). Trang ngang tự xoay để vừa khổ giấy. Lỗi khi in trên Windows không còn chặn lần in tiếp theo.
- **Chọn giao diện** sáng, tối hoặc theo hệ thống. Nhấn `Ctrl + A` để chọn tất cả và `Ctrl + D` để nhân bản.
- **Tẩy và chọn riêng** từng phần của nét bị tẩy đứt. Tẩy nhanh không còn bỏ sót nét. Khoanh chọn nhận được cả đường kẻ bằng thước.
- Sửa lỗi chữ bị chồng khi chỉnh sửa, giữ nền PDF trong ghi chú cũ và đọc lại tệp đã sửa trên máy khác khi không có thay đổi cục bộ đang chờ lưu.

[Tải FreeInk](https://huythedev.com/freeink/?lang=vi#download) · [Chuyển ghi chú từ bản cũ](https://huythedev.com/freeink/upgrade.html?lang=vi) · [Hướng dẫn sử dụng](https://huythedev.com/freeink/guide.html?lang=vi)

Các tệp hiện chưa ký số. FreeInk chưa mở được PDF có mật khẩu hoặc lớn hơn 300 MB. Nhập Word sẽ bỏ qua ảnh và bố cục phức tạp. Xuất chữ sang PDF chưa hỗ trợ emoji.
