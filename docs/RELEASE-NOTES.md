# FreeInk 1.5.1

[Tiếng Việt](#tiếng-việt) · [All versions](https://huythedev.com/freeink/changelog.html) · [Upgrade guide](https://huythedev.com/freeink/upgrade.html)

## Fixes

- **Pictures at the edge of the page keep their size.** Before, a picture whose middle lay at the edge could shrink or vanish when you resized it. After a second try, FreeInk could not open the note any more. This version opens such notes, without the lost picture.
- **Long texts follow the pointer.** Before, a text that is longer than its page jumped far up as soon as you moved it. With a very long text, saving the note as a `.freeink` file and backing up all notes then failed. Both work again.
- **Word files with a very thin picture**, such as a line, no longer close FreeInk during the import.
- **Titles stay on one line** when you paste a longer text into them.

## Which download?

| Your setup | What to do |
| --- | --- |
| New on Windows 10/11 x64 | Install `FreeInk-1.5.1-setup.exe`. |
| Windows, without installing | Open `FreeInk-1.5.1-rust-windows-x64.exe` directly. |
| FreeInk 1.0.1 or older on Windows | Choose **Updates → Download update → Restart to update** in the old app to copy your notes. |
| Old Windows MSI installation | Close FreeInk and install `FreeInk-1.4.0-x64.msi`. It then updates itself. |
| Apple silicon Mac | Back up any old notes, install `FreeInk-1.5.1-rust-macos-arm64.pkg` and open your backup. |
| Intel Mac | Use the [1.0.1 universal build](https://github.com/huythedev/freeink/releases/tag/v1.0.1). |
| Native 1.0.2 or newer | Check **••• → Updates** or wait for the automatic update. |

The files are unsigned, so you may see a first-launch warning. FreeInk cannot open PDFs over 300 MB. Word import omits complex layouts and WMF or EMF pictures, and says how many pictures are missing. PDF text export does not support emoji.

## Tiếng Việt

- **Ảnh ở mép trang giữ nguyên cỡ.** Trước đây, ảnh có tâm nằm ở mép trang có thể co lại hoặc biến mất khi bạn đổi cỡ. Nếu thử thêm lần nữa, FreeInk có thể không mở lại được ghi chú. Bản này mở được những ghi chú đó, trừ tấm ảnh đã mất.
- **Hộp chữ dài di chuyển đúng theo con trỏ.** Trước đây, hộp chữ dài hơn trang nhảy vọt lên ngay khi bạn di chuyển. Nếu chữ rất dài, sau đó bạn không lưu được ghi chú thành tệp `.freeink` và không sao lưu được mọi ghi chú. Nay cả hai đều chạy lại.
- **Tệp Word có ảnh rất mỏng**, như một đường kẻ, không còn làm FreeInk tự đóng khi nhập.
- **Tên ghi chú luôn nằm trên một dòng** khi bạn dán đoạn chữ dài vào.

[Tải FreeInk](https://huythedev.com/freeink/?lang=vi#download) · [Chuyển ghi chú từ bản cũ](https://huythedev.com/freeink/upgrade.html?lang=vi) · [Hướng dẫn sử dụng](https://huythedev.com/freeink/guide.html?lang=vi)

Các tệp hiện chưa ký số. FreeInk chưa mở được PDF lớn hơn 300 MB. Nhập Word sẽ bỏ qua bố cục phức tạp và ảnh WMF, EMF, và báo số ảnh bị thiếu. Xuất chữ sang PDF chưa hỗ trợ emoji.
