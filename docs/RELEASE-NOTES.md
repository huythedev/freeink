# FreeInk 1.5.0

[Tiếng Việt](#tiếng-việt) · [All versions](https://huythedev.com/freeink/changelog.html) · [Upgrade guide](https://huythedev.com/freeink/upgrade.html)

## New

- **Copy handwriting to any page.** Select with the lasso, then `Ctrl + C` or `Ctrl + X` and `Ctrl + V`, also in another note. What you paste stays editable. Other apps get a picture.
- **Word files keep more.** Pictures, the numbers and bullets of lists, and the rows of tables now come along.
- **PDFs with a password** open. FreeInk asks for it. The note keeps a copy without the password.
- **Two fingers move and zoom the page** on a touch screen, and pinching on a touchpad zooms. A hand resting beside the pen does neither.
- **The buttons of many drawing tablets work without setup.** They usually send the keys of Photoshop, so `B` now picks the pen, and `[` and `]` change its width.
- **Search notes without accents.** `bai giang` finds “Bài giảng”.
- **Safer updates.** If a later version does not run on your computer, FreeInk goes back to this one by itself.
- **Open files from your folders.** Right-click a PDF and choose **Open with ▸ FreeInk**. On a Mac, double-clicking a `.freeink` file works now, too.

## Faster

- FreeInk opens at once, however many notes you have. With 50 notes of 20 pages it took 1.7 seconds and 500 MB of memory; now 0.3 seconds and 131 MB.
- Notes take about half the space on your disk after you edit them. They look the same.
- Pages with many partly erased shapes, texts and pictures no longer slow down the pen.
- Ink reaches the screen up to one frame sooner while you write.
- Exporting all pages as pictures uses the whole processor.

## Fixes

- Undo and redo go to the page they change. Before, a stroke could go away on another page without you seeing it.
- On a long PDF page, a new picture could land out of sight.
- Exporting all pages as pictures replaced older pictures with the same names. The new ones now get other names.
- Saving a second note to the same `.freeink` file left both notes connected to it.

## Which download?

| Your setup | What to do |
| --- | --- |
| New on Windows 10/11 x64 | Install `FreeInk-1.5.0-setup.exe`. |
| Windows, without installing | Open `FreeInk-1.5.0-rust-windows-x64.exe` directly. |
| FreeInk 1.0.1 or older on Windows | Choose **Updates → Download update → Restart to update** in the old app to copy your notes. |
| Old Windows MSI installation | Close FreeInk and install `FreeInk-1.4.0-x64.msi`. It then updates itself. |
| Apple silicon Mac | Back up any old notes, install `FreeInk-1.5.0-rust-macos-arm64.pkg` and open your backup. |
| Intel Mac | Use the [1.0.1 universal build](https://github.com/huythedev/freeink/releases/tag/v1.0.1). |
| Native 1.0.2 or newer | Check **••• → Updates** or wait for the automatic update. |

The files are unsigned, so you may see a first-launch warning. FreeInk cannot open PDFs over 300 MB. Word import omits complex layouts and WMF or EMF pictures, and says how many pictures are missing. PDF text export does not support emoji.

## Tiếng Việt

- **Sao chép chữ viết sang trang bất kỳ.** Khoanh chọn, bấm `Ctrl + C` hoặc `Ctrl + X` rồi `Ctrl + V`, kể cả ở ghi chú khác. Phần dán vẫn sửa được. Ứng dụng khác nhận một bức ảnh.
- **Tệp Word giữ được nhiều hơn.** Ảnh, số thứ tự, dấu đầu dòng và hàng của bảng nay được giữ lại.
- **Mở được PDF có mật khẩu.** FreeInk sẽ hỏi mật khẩu. Ghi chú giữ một bản sao không còn mật khẩu.
- **Dùng hai ngón để di chuyển và phóng to trang** trên màn hình cảm ứng. Trên touchpad, chụm hai ngón để phóng to. Bàn tay đặt cạnh bút không làm trang chạy.
- **Nút cứng trên nhiều bảng vẽ dùng được ngay.** Các nút này thường gửi phím tắt của Photoshop, nên nay `B` chọn bút, còn `[` và `]` đổi độ dày nét.
- **Tìm ghi chú không cần gõ dấu.** Gõ `bai giang` vẫn ra “Bài giảng”.
- **Cập nhật an toàn hơn.** Nếu một bản sau này không chạy được trên máy của bạn, FreeInk tự quay về bản này.
- **Mở tệp ngay từ thư mục.** Bấm chuột phải vào PDF rồi chọn **Mở bằng ▸ FreeInk**. Trên Mac, nay bấm đúp vào tệp `.freeink` cũng mở được.
- **Nhanh hơn:** FreeInk mở ngay dù có nhiều ghi chú. Với 50 ghi chú, mỗi ghi chú 20 trang, trước đây mất 1,7 giây và 500 MB bộ nhớ, nay còn 0,3 giây và 131 MB. Ghi chú chiếm khoảng một nửa dung lượng sau khi bạn sửa. Trang có nhiều hình, chữ, ảnh bị tẩy một phần không còn làm chậm bút. Mực hiện sớm hơn tới một khung hình khi viết. Xuất mọi trang thành ảnh cũng nhanh hơn.
- **Sửa lỗi:** Hoàn tác và Làm lại nay chuyển tới trang vừa thay đổi. Trước đây một nét ở trang khác có thể mất mà bạn không thấy.
- **Sửa lỗi:** trên trang PDF dài, ảnh mới chèn có thể nằm ngoài màn hình.
- **Sửa lỗi:** xuất mọi trang thành ảnh ghi đè ảnh cũ trùng tên. Nay ảnh mới có tên khác.
- **Sửa lỗi:** lưu ghi chú thứ hai vào cùng một tệp `.freeink` khiến cả hai cùng liên kết với tệp đó.

[Tải FreeInk](https://huythedev.com/freeink/?lang=vi#download) · [Chuyển ghi chú từ bản cũ](https://huythedev.com/freeink/upgrade.html?lang=vi) · [Hướng dẫn sử dụng](https://huythedev.com/freeink/guide.html?lang=vi)

Các tệp hiện chưa ký số. FreeInk chưa mở được PDF lớn hơn 300 MB. Nhập Word sẽ bỏ qua bố cục phức tạp và ảnh WMF, EMF, và báo số ảnh bị thiếu. Xuất chữ sang PDF chưa hỗ trợ emoji.
