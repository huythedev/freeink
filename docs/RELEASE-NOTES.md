# FreeInk 1.10.0

[Tiếng Việt](#tiếng-việt) · [All versions](https://huythedev.com/freeink/changelog.html) · [Upgrade guide](https://huythedev.com/freeink/upgrade.html)

## A new print window on Windows

- **Save ▸ Print…** (`Ctrl + P`) opens a window that belongs to FreeInk and looks the same on Windows 10 and 11. It shows each page on its paper, with the edges that your printer cannot reach.
- Choose the printer, the pages, the number of copies, the paper size, color or black and white, and printing on both sides. FreeInk tells how many sheets of paper you need.
- **Printer settings…** opens everything else that your printer can do, such as its trays.
- The preview also works when FreeInk runs as administrator.

On a Mac, the print window of the system opens as before.

## Move and resize everything

- **Text:** drag a text or its frame to move it, also while you type. The corners change the size of the letters, the sides the length of the lines. Another click puts the cursor where you clicked.
- **Handwriting and shapes** can be resized, too: select them with the lasso and drag a corner.
- A color or width that you choose in the toolbar is given to what is selected.
- `Ctrl + V` also pastes text from other apps.

## Updates that you can follow

- While FreeInk downloads a new version, a button in the top bar shows how far it is. It then becomes **Restart to update**, or tells what went wrong and tries again with a click.
- **••• ▸ Check for updates** looks for a new version at once.

## Smoother to use

- The mark of the chosen tool slides to the next one, the sidebar slides in and out, pages move into view when you turn them, and windows and messages rise into place. The feature tour moves from part to part.
- Writing does not wait for any of this. If your computer is set to show no animations, FreeInk shows none.

## Fixed

- **PDF:** `Delete` takes blank lines away, too, and both `Delete` and `Backspace` also work from the line of text beside them.
- **PDF:** several typed lines in a blank space ran over the text below. That text now moves down, and typed lines are as long as those of the page.
- **PDF:** on a page with columns above each other, making room in both could cover a part of the text on the screen. Every part has its own place now. Such a page is put right the next time you add or remove a line on it.
- **PDF:** Enter next to the thick border of a table made a black box.
- **PDF:** a Vietnamese letter that got its accent while the app was busy could take an empty line away.
- **Word:** the app could close when you wrote with the pen right after an edit that made the document a page shorter.
- **Word:** when an edit is not possible, such as pasting several lines in the middle of a page break, the selected text stays as it was.
- **Windows:** an update started from Git Bash did not wait until the app had closed.
- In a narrow sidebar, the **Shortcuts** button lay under the button for dark mode. In a small window, the title of the note lay under **Undo**.

Good to know: if you come from 1.7.0 or older, install 1.10.0 on every computer you use. Versions before 1.8.0 show Word notes as blank pages, and PDF pages without the added room.

## Which download?

| Your setup | What to do |
| --- | --- |
| New on Windows 10/11 x64 | Install `FreeInk-1.10.0-setup.exe`. |
| Windows, without installing | Open `FreeInk-1.10.0-rust-windows-x64.exe` directly. |
| FreeInk 1.0.1 or older on Windows | Choose **Updates → Download update → Restart to update** in the old app to copy your notes. |
| Old Windows MSI installation | Close FreeInk and install `FreeInk-1.4.0-x64.msi`. It then updates itself. |
| Apple silicon Mac | Back up any old notes, install `FreeInk-1.10.0-rust-macos-arm64.pkg` and open your backup. |
| Intel Mac | Use the [1.0.1 universal build](https://github.com/huythedev/freeink/releases/tag/v1.0.1). |
| Native 1.0.2 or newer | Check **••• → Updates** or wait for the automatic update. |

The files are unsigned, so you may see a first-launch warning. FreeInk cannot open PDFs over 300 MB. PDF text export does not support emoji.

## Tiếng Việt

**Cửa sổ in mới trên Windows**

- **Lưu ▸ In…** (`Ctrl + P`) mở cửa sổ in của riêng FreeInk, giống nhau trên Windows 10 và 11. Mỗi trang hiện trên đúng tờ giấy của nó, kể cả phần mép mà máy in không in tới.
- Chọn máy in, trang cần in, số bản, khổ giấy, in màu hay đen trắng và in hai mặt. FreeInk cho biết cần bao nhiêu tờ giấy.
- **Cài đặt máy in…** mở những phần còn lại của máy in, như khay giấy.
- Vẫn xem trước được khi FreeInk chạy bằng quyền quản trị.

Trên Mac, cửa sổ in của hệ thống vẫn mở như trước.

**Di chuyển và đổi cỡ mọi thứ**

- **Chữ:** kéo chữ hoặc khung của nó để di chuyển, cả khi đang gõ. Kéo góc để đổi cỡ chữ, kéo hai bên để đổi độ dài dòng. Bấm lại vào chữ thì con trỏ nằm đúng chỗ vừa bấm.
- **Nét viết và hình vẽ** cũng đổi cỡ được: khoanh chọn rồi kéo góc.
- Màu hoặc độ dày bạn chọn trên thanh công cụ được đổi luôn cho phần đang chọn.
- `Ctrl + V` dán được cả chữ từ ứng dụng khác.

**Theo dõi được quá trình cập nhật**

- Khi FreeInk tải bản mới, một nút trên thanh trên cùng cho biết đã tải bao nhiêu. Tải xong, nút đổi thành **Khởi động lại để cập nhật**. Nếu có lỗi, nút báo lỗi và bấm vào để thử lại.
- **••• ▸ Kiểm tra cập nhật** tìm bản mới ngay.

**Dùng mượt hơn**

- Ô sáng lướt sang công cụ vừa chọn, thanh bên trượt ra vào, trang giấy trượt tới khi bạn lật trang, cửa sổ và thông báo nhẹ nhàng hiện lên. Phần giới thiệu tính năng cũng di chuyển mượt từ chỗ này sang chỗ khác.
- Nét viết không phải chờ các chuyển động này. Nếu máy đang tắt hiệu ứng chuyển động, FreeInk cũng tắt theo.

**Đã sửa**

- **PDF:** `Delete` cũng xóa được dòng trống. Cả `Delete` và `Backspace` đều dùng được khi con trỏ nằm ở dòng chữ ngay cạnh chỗ trống.
- **PDF:** gõ nhiều dòng vào chỗ trống bị đè lên chữ bên dưới. Giờ phần bên dưới tự dời xuống, và dòng gõ dài bằng dòng của trang.
- **PDF:** trên trang có các khối cột nằm trên dưới nhau, chừa chỗ ở cả hai khối có thể che mất một phần chữ trên màn hình. Giờ mỗi phần có chỗ riêng. Trang đã bị như vậy sẽ tự đúng lại khi bạn thêm hoặc bớt một dòng trên đó.
- **PDF:** bấm Enter cạnh đường viền dày của bảng tạo ra một khối đen.
- **PDF:** gõ chữ có dấu đúng lúc app đang bận có thể làm mất một dòng trống.
- **Word:** app có thể tự đóng khi bạn viết bút ngay sau một lần sửa làm tài liệu ngắn đi một trang.
- **Word:** khi không sửa được, ví dụ dán nhiều dòng vào đoạn có ngắt trang ở giữa, chữ đang chọn vẫn giữ nguyên.
- **Windows:** nếu mở app từ Git Bash, bước cập nhật không đợi app đóng hẳn.
- Khi thanh bên hẹp, nút **Shortcuts** (bản tiếng Anh) nằm đè dưới nút giao diện tối. Khi cửa sổ nhỏ, tên ghi chú nằm đè dưới nút **Hoàn tác**.

Cần biết: nếu bạn đang dùng 1.7.0 trở về trước, hãy cài 1.10.0 trên mọi máy bạn dùng. Các bản trước 1.8.0 hiện ghi chú Word thành trang trắng, và hiện trang PDF mà không có chỗ trống đã thêm.

[Tải FreeInk](https://huythedev.com/freeink/?lang=vi#download) · [Chuyển ghi chú từ bản cũ](https://huythedev.com/freeink/upgrade.html?lang=vi) · [Hướng dẫn sử dụng](https://huythedev.com/freeink/guide.html?lang=vi)

Các tệp hiện chưa ký số. FreeInk chưa mở được PDF lớn hơn 300 MB. Xuất chữ sang PDF chưa hỗ trợ emoji.
