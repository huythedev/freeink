# FreeInk 1.5.2

[Tiếng Việt](#tiếng-việt) · [All versions](https://huythedev.com/freeink/changelog.html) · [Upgrade guide](https://huythedev.com/freeink/upgrade.html)

## Fixes

**Your notes**

- **A lost library comes back.** If the file with your notes was deleted or is empty, FreeInk now opens its newest backup and says so. Before, it began an empty library, and three days later the good backups were gone.
- **A note that makes FreeInk close** no longer does so at every start: the next start opens another note. Text with Arabic or Hebrew letters next to some rare characters did this, also in a note from someone else. Such text now opens.
- **Text is saved while you type it.** Before, it was saved only when you closed the text box, although the bar said “Saved”.
- **`Ctrl + S` keeps newer work of another computer.** If a linked `.freeink` file was changed elsewhere, its version becomes a note of its own before yours is saved.
- **One damaged note or item no longer stops the rest.** Restoring and backing up all notes leave out only the damaged ones and say how many. They stay in the list as “Damaged”.

**PDF and Word**

- **Writing on an exported PDF again keeps the first ink.** Before, the second export lost it. If that happened to you, export the original note once more.
- **Formulas made with the equation tool of Word become text**, such as `y = (x+1)/x²`. Before, they were missing without a word. Lists from Pandoc and similar programs keep their numbers.

**Writing and editing**

- The text box stays on its text, also at the bottom of the window, and letters go to the title or search when you click there.
- Erasing on a full page is much faster. Resting the pen to fill in a dot stays smooth.
- Shortcuts keep working after Windows recognises a palm. Closing the window keeps the stroke you are drawing.

## Which download?

| Your setup | What to do |
| --- | --- |
| New on Windows 10/11 x64 | Install `FreeInk-1.5.2-setup.exe`. |
| Windows, without installing | Open `FreeInk-1.5.2-rust-windows-x64.exe` directly. |
| FreeInk 1.0.1 or older on Windows | Choose **Updates → Download update → Restart to update** in the old app to copy your notes. |
| Old Windows MSI installation | Close FreeInk and install `FreeInk-1.4.0-x64.msi`. It then updates itself. |
| Apple silicon Mac | Back up any old notes, install `FreeInk-1.5.2-rust-macos-arm64.pkg` and open your backup. |
| Intel Mac | Use the [1.0.1 universal build](https://github.com/huythedev/freeink/releases/tag/v1.0.1). |
| Native 1.0.2 or newer | Check **••• → Updates** or wait for the automatic update. |

The files are unsigned, so you may see a first-launch warning. FreeInk cannot open PDFs over 300 MB. Word import omits complex layouts and WMF or EMF pictures, and says how many pictures are missing. PDF text export does not support emoji.

## Tiếng Việt

**Ghi chú của bạn**

- **Thư viện bị mất sẽ tự trở lại.** Nếu tệp chứa ghi chú bị xóa hoặc rỗng, FreeInk mở bản sao lưu mới nhất và báo cho bạn. Trước đây, ứng dụng tạo thư viện trống, và ba ngày sau các bản sao tốt cũng mất.
- **Ghi chú làm FreeInk tự đóng** không còn làm vậy ở mọi lần mở: lần sau ứng dụng mở ghi chú khác. Chữ Ả Rập hoặc Do Thái nằm cạnh vài ký tự hiếm từng gây lỗi này, kể cả trong ghi chú người khác gửi. Nay những đoạn chữ đó mở được.
- **Chữ được lưu ngay trong lúc gõ.** Trước đây, chữ chỉ được lưu khi bạn đóng ô chữ, dù thanh trên ghi “Đã lưu”.
- **`Ctrl + S` giữ lại phần mới hơn của máy khác.** Nếu tệp `.freeink` liên kết đã được sửa ở nơi khác, bản đó thành một ghi chú riêng trước khi bản của bạn được lưu.
- **Một ghi chú hoặc chi tiết hỏng không còn chặn phần còn lại.** Khôi phục và sao lưu tất cả ghi chú chỉ bỏ phần hỏng và báo số lượng. Ghi chú hỏng vẫn nằm trong danh sách với nhãn “Hỏng”.

**PDF và Word**

- **Viết tiếp lên PDF đã xuất vẫn giữ nét cũ.** Trước đây, lần xuất thứ hai làm mất nét của lần đầu. Nếu bạn từng gặp, hãy xuất lại từ ghi chú gốc.
- **Công thức tạo bằng công cụ phương trình của Word thành chữ**, như `y = (x+1)/x²`. Trước đây, chúng biến mất mà không báo. Danh sách từ Pandoc và các chương trình tương tự giữ được số thứ tự.

**Viết và sửa**

- Ô chữ nằm đúng trên chữ, cả khi ở gần đáy cửa sổ. Bấm vào tiêu đề hoặc ô tìm thì chữ gõ vào đúng chỗ đó.
- Tẩy trên trang dày nét nhanh hơn nhiều. Giữ bút để tô một chấm vẫn mượt.
- Phím tắt vẫn chạy sau khi Windows nhận ra lòng bàn tay. Đóng cửa sổ vẫn giữ nét đang vẽ.

[Tải FreeInk](https://huythedev.com/freeink/?lang=vi#download) · [Chuyển ghi chú từ bản cũ](https://huythedev.com/freeink/upgrade.html?lang=vi) · [Hướng dẫn sử dụng](https://huythedev.com/freeink/guide.html?lang=vi)

Các tệp hiện chưa ký số. FreeInk chưa mở được PDF lớn hơn 300 MB. Nhập Word sẽ bỏ qua bố cục phức tạp và ảnh WMF, EMF, và báo số ảnh bị thiếu. Xuất chữ sang PDF chưa hỗ trợ emoji.
