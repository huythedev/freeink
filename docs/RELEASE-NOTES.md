# FreeInk 1.2.1

[Tiếng Việt](#tiếng-việt) · [All versions](https://huythedev.com/freeink/changelog.html) · [Upgrade guide](https://huythedev.com/freeink/upgrade.html)

## Fixes

- **Saved notes survive a power cut.** Each save now reaches the disk at once. Before, a power cut or a crash of the computer could take back notes that FreeInk showed as saved.
- **One print window at a time.** On a slow or busy PC, the first `Ctrl + P` could open the old print dialog together with a new print window that stayed empty. Now only one window opens. If it stays empty, close it and print again.
- **Damaged Word files** can no longer freeze the app during import.

## Which download?

| Your setup | What to do |
| --- | --- |
| New on Windows 10/11 x64 | Install `FreeInk-1.2.1-setup.exe`. |
| Windows, without installing | Open `FreeInk-1.2.1-rust-windows-x64.exe` directly. |
| FreeInk 1.0.1 or older on Windows | Choose **Updates → Download update → Restart to update** in the old app to copy your notes. |
| Old Windows MSI installation | Close FreeInk and install `FreeInk-1.2.0-x64.msi`. |
| Apple silicon Mac | Back up any old notes, install `FreeInk-1.2.1-rust-macos-arm64.pkg` and open your backup. |
| Intel Mac | Use the [1.0.1 universal build](https://github.com/huythedev/freeink/releases/tag/v1.0.1). |
| Native 1.0.2 or newer | Check **••• → Updates** or wait for the automatic update. |

The files are unsigned, so you may see a first-launch warning. FreeInk cannot open password-protected PDFs or PDFs over 300 MB. Word import omits pictures and complex layouts. PDF text export does not support emoji.

## Tiếng Việt

- **Mất điện không còn làm mất ghi chú đã lưu.** Mỗi lần lưu, ghi chú được ghi xuống đĩa ngay. Trước đây, mất điện hoặc máy treo có thể làm mất cả phần FreeInk đã báo là đã lưu.
- **Chỉ mở một cửa sổ in.** Trên máy chậm hoặc đang bận, lần nhấn `Ctrl + P` đầu tiên có thể mở hộp thoại in cũ cùng lúc với cửa sổ in mới bị trống. Giờ chỉ một cửa sổ mở ra. Nếu cửa sổ đó trống, hãy đóng rồi in lại.
- **Tệp Word hỏng** không còn làm treo ứng dụng khi nhập.

[Tải FreeInk](https://huythedev.com/freeink/?lang=vi#download) · [Chuyển ghi chú từ bản cũ](https://huythedev.com/freeink/upgrade.html?lang=vi) · [Hướng dẫn sử dụng](https://huythedev.com/freeink/guide.html?lang=vi)

Các tệp hiện chưa ký số. FreeInk chưa mở được PDF có mật khẩu hoặc lớn hơn 300 MB. Nhập Word sẽ bỏ qua ảnh và bố cục phức tạp. Xuất chữ sang PDF chưa hỗ trợ emoji.
