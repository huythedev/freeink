# FreeInk 1.3.0

[Tiếng Việt](#tiếng-việt) · [All versions](https://huythedev.com/freeink/changelog.html) · [Upgrade guide](https://huythedev.com/freeink/upgrade.html)

## New

- **Automatic backup.** FreeInk copies all notes once a day and keeps the newest three copies. If your library is ever damaged, FreeInk opens the newest copy by itself and keeps the damaged file. **Save ▸ Automatic backup of …** shows the copies, and **Import** opens them.
- **Long notebooks stay smooth while saving.** FreeInk now writes only the pages you changed. In a full notebook of 100 pages, a save took 255 ms and now takes 15 ms (Apple M5).
- **Smaller PDFs.** Exported handwriting takes less than half the space, with the same quality: 41 MB instead of 101 MB for 50 full pages.

After this update, FreeInk 1.2 and older cannot show notes that 1.3 saved. The notes stay safe, and 1.3 opens them again.

## Which download?

| Your setup | What to do |
| --- | --- |
| New on Windows 10/11 x64 | Install `FreeInk-1.3.0-setup.exe`. |
| Windows, without installing | Open `FreeInk-1.3.0-rust-windows-x64.exe` directly. |
| FreeInk 1.0.1 or older on Windows | Choose **Updates → Download update → Restart to update** in the old app to copy your notes. |
| Old Windows MSI installation | Close FreeInk and install `FreeInk-1.2.0-x64.msi`. |
| Apple silicon Mac | Back up any old notes, install `FreeInk-1.3.0-rust-macos-arm64.pkg` and open your backup. |
| Intel Mac | Use the [1.0.1 universal build](https://github.com/huythedev/freeink/releases/tag/v1.0.1). |
| Native 1.0.2 or newer | Check **••• → Updates** or wait for the automatic update. |

The files are unsigned, so you may see a first-launch warning. FreeInk cannot open password-protected PDFs or PDFs over 300 MB. Word import omits pictures and complex layouts. PDF text export does not support emoji.

## Tiếng Việt

- **Tự động sao lưu.** FreeInk sao lưu mọi ghi chú mỗi ngày một lần và giữ ba bản mới nhất. Nếu thư viện bị hỏng, FreeInk tự mở bản mới nhất và giữ lại tệp hỏng. Bấm **Lưu ▸ Bản sao lưu tự động ngày …** để xem các bản sao, dùng **Nhập tệp** để mở chúng.
- **Sổ dài vẫn mượt khi lưu.** FreeInk chỉ ghi những trang bạn vừa sửa. Với sổ đầy 100 trang, mỗi lần lưu mất 15 ms thay vì 255 ms (Apple M5).
- **PDF nhẹ hơn.** Chữ viết xuất ra chiếm chưa tới một nửa dung lượng cũ, chất lượng giữ nguyên: 50 trang đầy còn 41 MB thay vì 101 MB.

Sau khi cập nhật, FreeInk 1.2 trở về trước không hiển thị được ghi chú mà bản 1.3 đã lưu. Ghi chú vẫn an toàn và bản 1.3 mở lại được.

[Tải FreeInk](https://huythedev.com/freeink/?lang=vi#download) · [Chuyển ghi chú từ bản cũ](https://huythedev.com/freeink/upgrade.html?lang=vi) · [Hướng dẫn sử dụng](https://huythedev.com/freeink/guide.html?lang=vi)

Các tệp hiện chưa ký số. FreeInk chưa mở được PDF có mật khẩu hoặc lớn hơn 300 MB. Nhập Word sẽ bỏ qua ảnh và bố cục phức tạp. Xuất chữ sang PDF chưa hỗ trợ emoji.
