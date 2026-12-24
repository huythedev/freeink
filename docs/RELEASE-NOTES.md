# FreeInk 1.8.0

[Tiếng Việt](#tiếng-việt) · [All versions](https://huythedev.com/freeink/changelog.html) · [Upgrade guide](https://huythedev.com/freeink/upgrade.html)

## Room for your answers

- **Press Enter in a PDF.** Choose the **Text** tool, click at the end of a question and press `Enter` for each blank line you need. What is below moves down together with your ink, and goes to an extra page when there is no space left. `Backspace` takes a line away. Works on PDFs and scans, and an exported PDF keeps its original text and vector graphics.
- **Word files are notes.** A `.docx` that you open is in your list of notes and saves itself there, also when you close FreeInk. You can keep it as a `.freeink` file. The `.docx` itself changes only when you press `Ctrl + S`.

## Fixed in Word files

- Blank lines under a numbered question stay without a number in Word too, and deleting a blank line keeps the number of the question below it.
- Blank lines at the end of a section or before a page break stay on the page where you see them.
- Text and ink below a table or form at the very end of a document can be saved.
- Text typed next to a symbol has the font of the text around it, and ink that is in line with the text stays there.
- `Delete` in a blank line with handwriting removes the line below it and leaves the handwriting.
- Holding `Enter`, drawing and scrolling are much faster in long files, and the arrow keys no longer get stuck in a table that goes over two pages.

Good to know: install 1.8.0 on every computer you use. Older versions show Word notes as blank pages, and PDF pages without the added room; do not edit such notes there. The words of a PDF itself cannot be changed.

## Which download?

| Your setup | What to do |
| --- | --- |
| New on Windows 10/11 x64 | Install `FreeInk-1.8.0-setup.exe`. |
| Windows, without installing | Open `FreeInk-1.8.0-rust-windows-x64.exe` directly. |
| FreeInk 1.0.1 or older on Windows | Choose **Updates → Download update → Restart to update** in the old app to copy your notes. |
| Old Windows MSI installation | Close FreeInk and install `FreeInk-1.4.0-x64.msi`. It then updates itself. |
| Apple silicon Mac | Back up any old notes, install `FreeInk-1.8.0-rust-macos-arm64.pkg` and open your backup. |
| Intel Mac | Use the [1.0.1 universal build](https://github.com/huythedev/freeink/releases/tag/v1.0.1). |
| Native 1.0.2 or newer | Check **••• → Updates** or wait for the automatic update. |

The files are unsigned, so you may see a first-launch warning. FreeInk cannot open PDFs over 300 MB. PDF text export does not support emoji.

## Tiếng Việt

**Chừa chỗ để giải bài**

- **Bấm Enter ngay trong PDF.** Chọn công cụ **Văn bản**, bấm vào cuối câu hỏi rồi bấm `Enter`, mỗi lần thêm một dòng trống. Phần bên dưới dời xuống cùng nét viết, hết chỗ thì sang một trang thêm. `Backspace` bỏ bớt một dòng. Dùng được cho cả PDF scan, và PDF xuất ra vẫn giữ chữ và hình vector gốc.
- **Tệp Word là một ghi chú.** Tệp `.docx` bạn mở nằm trong danh sách ghi chú và tự lưu ở đó, kể cả khi đóng FreeInk. Bạn lưu nó thành tệp `.freeink` được. Tệp `.docx` gốc chỉ thay đổi khi bạn bấm `Ctrl + S`.

**Đã sửa trong tệp Word**

- Dòng trống dưới câu hỏi có đánh số không còn bị đánh số khi mở bằng Word, và xóa dòng trống thì câu hỏi bên dưới vẫn giữ số.
- Dòng trống ở cuối phần (section) hoặc trước chỗ ngắt trang nằm đúng trang bạn thấy.
- Lưu được chữ và nét ở dưới bảng hoặc biểu mẫu nằm cuối tài liệu.
- Chữ gõ cạnh ký hiệu có đúng phông của chữ xung quanh, và nét nằm cùng dòng với chữ giữ nguyên chỗ.
- Bấm `Delete` ở dòng trống có nét viết thì bỏ dòng bên dưới, nét viết vẫn còn.
- Giữ `Enter`, viết và cuộn trong tệp dài nhanh hơn nhiều, và phím mũi tên không còn bị kẹt trong bảng dài qua hai trang.

Cần biết: hãy cài 1.8.0 trên mọi máy bạn dùng. Bản cũ hiện ghi chú Word thành trang trắng, và hiện trang PDF mà không có chỗ trống đã thêm; đừng sửa các ghi chú đó ở bản cũ. Chưa sửa được chữ có sẵn trong PDF.

[Tải FreeInk](https://huythedev.com/freeink/?lang=vi#download) · [Chuyển ghi chú từ bản cũ](https://huythedev.com/freeink/upgrade.html?lang=vi) · [Hướng dẫn sử dụng](https://huythedev.com/freeink/guide.html?lang=vi)

Các tệp hiện chưa ký số. FreeInk chưa mở được PDF lớn hơn 300 MB. Xuất chữ sang PDF chưa hỗ trợ emoji.
