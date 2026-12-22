# FreeInk 1.4.0

[Tiếng Việt](#tiếng-việt) · [All versions](https://huythedev.com/freeink/changelog.html) · [Upgrade guide](https://huythedev.com/freeink/upgrade.html)

## New

- **Backups outside your computer.** Choose a USB drive or a cloud folder under **Save ▸ Automatic backup…**, and FreeInk puts every daily copy there, too. Your notes then survive a broken disk. If the drive is missing or a backup fails, FreeInk tells you.
- **Large libraries need less space.** When the copies take more than 1 GB together, FreeInk keeps two instead of three.

## Fixes

- If your library and the newest copy are both damaged, FreeInk opens the next older copy. Before, it opened none.
- If the computer stops while FreeInk replaces a damaged library, the next start finishes that. Before, FreeInk could open with an empty list of notes. The notes were still in the backup.

Moving from FreeInk 1.0.1 or older also got simpler: if it fails, you can try again. FreeInk 1.2 and older cannot show notes that 1.3 or newer saved. The notes stay safe.

## Which download?

| Your setup | What to do |
| --- | --- |
| New on Windows 10/11 x64 | Install `FreeInk-1.4.0-setup.exe`. |
| Windows, without installing | Open `FreeInk-1.4.0-rust-windows-x64.exe` directly. |
| FreeInk 1.0.1 or older on Windows | Choose **Updates → Download update → Restart to update** in the old app to copy your notes. |
| Old Windows MSI installation | Close FreeInk and install `FreeInk-1.4.0-x64.msi`. |
| Apple silicon Mac | Back up any old notes, install `FreeInk-1.4.0-rust-macos-arm64.pkg` and open your backup. |
| Intel Mac | Use the [1.0.1 universal build](https://github.com/huythedev/freeink/releases/tag/v1.0.1). |
| Native 1.0.2 or newer | Check **••• → Updates** or wait for the automatic update. |

The files are unsigned, so you may see a first-launch warning. FreeInk cannot open password-protected PDFs or PDFs over 300 MB. Word import omits pictures and complex layouts. PDF text export does not support emoji.

## Tiếng Việt

- **Sao lưu ra ngoài máy.** Chọn ổ USB hoặc thư mục đám mây trong **Lưu ▸ Sao lưu tự động…**, FreeInk sẽ chép thêm bản sao mỗi ngày vào đó. Ghi chú vẫn còn khi ổ đĩa hỏng. Nếu ổ chưa cắm hoặc sao lưu thất bại, FreeInk sẽ báo.
- **Thư viện lớn đỡ tốn chỗ.** Khi các bản sao chiếm tổng cộng hơn 1 GB, FreeInk giữ hai bản thay vì ba.
- **Sửa lỗi:** khi cả thư viện và bản sao mới nhất đều hỏng, FreeInk mở bản cũ hơn. Trước đây không mở bản nào.
- **Sửa lỗi:** nếu máy tắt đúng lúc FreeInk đang thay thư viện hỏng, lần mở sau sẽ làm tiếp. Trước đây FreeInk có thể mở ra danh sách trống, dù ghi chú vẫn còn trong bản sao.

Chuyển từ FreeInk 1.0.1 trở về trước cũng đơn giản hơn: nếu lỗi, bạn có thể thử lại. FreeInk 1.2 trở về trước không hiển thị được ghi chú mà bản 1.3 trở lên đã lưu. Ghi chú vẫn an toàn.

[Tải FreeInk](https://huythedev.com/freeink/?lang=vi#download) · [Chuyển ghi chú từ bản cũ](https://huythedev.com/freeink/upgrade.html?lang=vi) · [Hướng dẫn sử dụng](https://huythedev.com/freeink/guide.html?lang=vi)

Các tệp hiện chưa ký số. FreeInk chưa mở được PDF có mật khẩu hoặc lớn hơn 300 MB. Nhập Word sẽ bỏ qua ảnh và bố cục phức tạp. Xuất chữ sang PDF chưa hỗ trợ emoji.
