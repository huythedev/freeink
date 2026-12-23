# FreeInk 1.6.0

[Tiếng Việt](#tiếng-việt) · [All versions](https://huythedev.com/freeink/changelog.html) · [Upgrade guide](https://huythedev.com/freeink/upgrade.html)

## New

- **Footnotes and endnotes of Word files** come with the text. They follow at the end of the note, by the small numbers in the text, as in `word¹`. Before, they were left out without a word.

## Fixes

- **Arrows and symbols in Word files stay.** Word turns `-->` into a sign of a special font, and FreeInk dropped it. The same happened to Greek letters, check marks and other signs from the fonts Symbol and Wingdings. A sign that FreeInk does not know becomes `�`.
- **Page numbers in some tables of contents from Word** no longer stick to the title: “Chapter 1” on page 5 was “Chapter 15”.
- **Long words in Arabic or Hebrew text keep all their letters.** Before, a word such as a web address that was wider than its text box lost some, on the page and in PDFs.
- **If the file with your notes is lost and none of its backups can be opened,** FreeInk now says so, and where another copy may be.
- Text that you type and delete again no longer leaves a linked file marked as “Unsaved”.

## Which download?

| Your setup | What to do |
| --- | --- |
| New on Windows 10/11 x64 | Install `FreeInk-1.6.0-setup.exe`. |
| Windows, without installing | Open `FreeInk-1.6.0-rust-windows-x64.exe` directly. |
| FreeInk 1.0.1 or older on Windows | Choose **Updates → Download update → Restart to update** in the old app to copy your notes. |
| Old Windows MSI installation | Close FreeInk and install `FreeInk-1.4.0-x64.msi`. It then updates itself. |
| Apple silicon Mac | Back up any old notes, install `FreeInk-1.6.0-rust-macos-arm64.pkg` and open your backup. |
| Intel Mac | Use the [1.0.1 universal build](https://github.com/huythedev/freeink/releases/tag/v1.0.1). |
| Native 1.0.2 or newer | Check **••• → Updates** or wait for the automatic update. |

The files are unsigned, so you may see a first-launch warning. FreeInk cannot open PDFs over 300 MB. Word import omits complex layouts and WMF or EMF pictures, and says how many pictures are missing. PDF text export does not support emoji.

## Tiếng Việt

**Mới**

- **Chú thích cuối trang và cuối bài của tệp Word** được nhập cùng văn bản. Chúng nằm ở cuối ghi chú, theo số nhỏ trong văn bản, như `chữ¹`. Trước đây, chúng bị bỏ mà không báo.

**Đã sửa**

- **Mũi tên và ký hiệu trong tệp Word không còn bị mất.** Word đổi `-->` thành ký hiệu của một font riêng, và FreeInk từng bỏ qua nó. Chữ Hy Lạp, dấu tích và các ký hiệu khác từ font Symbol và Wingdings cũng vậy. Ký hiệu mà FreeInk không biết hiện thành `�`.
- **Số trang trong một số mục lục của Word** không còn dính vào tên mục: “Chương 1” ở trang 5 từng thành “Chương 15”.
- **Từ dài trong đoạn chữ Ả Rập hoặc Do Thái giữ đủ chữ.** Trước đây, một từ rộng hơn ô chữ, như địa chỉ web, bị mất vài chữ trên trang và trong PDF.
- **Nếu tệp chứa ghi chú bị mất và mọi bản sao lưu đều không mở được,** FreeInk nay báo cho bạn, và chỉ nơi có thể còn bản khác.
- Chữ gõ rồi xóa ngay không còn làm tệp liên kết hiện là “chưa lưu”.

[Tải FreeInk](https://huythedev.com/freeink/?lang=vi#download) · [Chuyển ghi chú từ bản cũ](https://huythedev.com/freeink/upgrade.html?lang=vi) · [Hướng dẫn sử dụng](https://huythedev.com/freeink/guide.html?lang=vi)

Các tệp hiện chưa ký số. FreeInk chưa mở được PDF lớn hơn 300 MB. Nhập Word sẽ bỏ qua bố cục phức tạp và ảnh WMF, EMF, và báo số ảnh bị thiếu. Xuất chữ sang PDF chưa hỗ trợ emoji.
