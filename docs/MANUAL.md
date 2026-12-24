# FreeInk user guide / Hướng dẫn sử dụng FreeInk

[Tiếng Việt](#tiếng-việt) · [English](#english)

[Download FreeInk](https://huythedev.com/freeink/#download) · [Changelog](https://huythedev.com/freeink/changelog.html) · [Upgrade from Electron](https://huythedev.com/freeink/upgrade.html)

## Tiếng Việt

Hướng dẫn cho **FreeInk 1.12.1**. Trên Mac, dùng `Cmd` (⌘) thay cho `Ctrl`.

**Lần đầu sử dụng** — Trên Windows 10/11 x64, tải và chạy bộ cài có đuôi `-setup.exe`. Bộ cài không cần quyền quản trị viên. Muốn chạy thẳng mà không cài, dùng tệp có đuôi `-rust-windows-x64.exe`. Trên Mac dùng chip Apple, cài tệp `.pkg`. Các tệp hiện chưa ký số. Nếu đã có ghi chú ở bản cũ, hãy [xem cách chuyển ghi chú](https://huythedev.com/freeink/upgrade.html?lang=vi) trước.

**Giới thiệu tính năng** — Bấm nút **?** ở góc dưới bên trái, hoặc **•••** ▸ **Giới thiệu tính năng**. FreeInk lần lượt làm sáng từng phần của cửa sổ và cho biết phần đó dùng để làm gì. Bấm **Tiếp** hoặc `Enter` để đi tiếp, `Esc` để dừng.

### 1. Ghi chú và trang

- **+ Ghi chú mới** (`Ctrl + N`): đặt tên và chọn mẫu giấy.
- Danh sách bên trái: tìm, mở, và nút **•••** để đổi tên, nhân bản, xuất hoặc xóa. Nút cạnh logo ẩn/hiện danh sách.
- Cuộn tiếp khi đã hết trang cuối: thêm một trang mới cùng loại giấy. Trang cuối còn trống thì không thêm; **Hoàn tác** bỏ trang vừa thêm.
- Thanh dưới: chuyển trang, **Thêm trang**, đổi **Giấy**, phóng to/thu nhỏ, **Vừa trang**.
- Menu **•••** ở góc trên bên phải: giao diện sáng/tối, ngôn ngữ, làm mượt nét, lực nhấn bút, nhân bản/xóa trang.
- Ghi chú tự lưu trên máy khoảng 1 giây sau khi bạn dừng viết. Không có tài khoản, không gửi lên máy chủ, không đồng bộ đám mây.

### 2. Viết và vẽ

- **Bút mực, bút chì, bút đánh dấu, văn bản:** mỗi công cụ nhớ màu và độ dày riêng. Bấm **+** cạnh các ô màu để chọn màu khác.
- **Bút đánh dấu theo chữ:** kéo qua chữ trong PDF, tệp Word hoặc chữ bạn đã gõ, màu sẽ phủ gọn từng từ. Chạm một cái để đánh dấu một từ. Chỗ không có chữ, như trang trắng hay PDF quét, thì bút vẽ như thường. Bấm lần nữa vào **Bút đánh dấu** để chọn **Theo chữ** hoặc **Tự do**. Trong tệp Word, đánh dấu lại đúng chỗ đó bằng cùng màu để bỏ.
- **Lực nhấn bút:** nhấn mạnh thì nét đậm. Tắt trong menu **•••** nếu muốn mọi nét đều nhau.
- **Tẩy:** *Xóa đối tượng* xóa cả nét; *Tẩy từng phần* chỉ xóa chỗ đầu tẩy đi qua. Một nét bị tẩy đứt làm hai thì mỗi phần được chọn hoặc xóa riêng. Lật đầu tẩy của bút cũng dùng được.
- **Hình dạng:** đường thẳng, mũi tên, chữ nhật, elip, tam giác. **Thước:** nét bút thành đường thẳng, đậm nhạt theo lực bút.
- **Văn bản:** bấm lên trang để gõ, bấm vào chữ có sẵn để sửa. Kéo khung hoặc kéo chữ để di chuyển, kéo nút ở góc để đổi cỡ chữ, nút hai bên để đổi độ dài dòng. `Esc`, `Ctrl + Enter` hoặc bấm ra ngoài để xong. Dán chữ từ ứng dụng khác bằng `Ctrl + V`. Chọn phông trên thanh công cụ, dùng được mọi phông có trên máy.
- **Khoanh chọn:** khoanh quanh hoặc bấm vào nét, rồi kéo để di chuyển. Kéo nút ở góc để đổi cỡ, giữ `Shift` để đổi cả tỉ lệ. Chọn màu hoặc độ dày trên thanh công cụ để đổi cho phần đã chọn. Bấm lần nữa vào chữ để sửa chữ. Thanh nhỏ phía trên có đưa lên/xuống, sao chép, nhân bản, xóa. `Ctrl + C` / `Ctrl + X` rồi `Ctrl + V` chuyển phần đã chọn sang trang hoặc ghi chú khác mà vẫn sửa được. Ứng dụng khác nhận một bức ảnh.
- Cuộn để di chuyển trang, `Ctrl` + cuộn để phóng to, giữ `Space` để kéo trang. Trên màn hình cảm ứng, dùng hai ngón để di chuyển và phóng to. Trên touchpad, chụm hai ngón để phóng to.

### 3. Mở tệp và chèn ảnh

- **Nhập tệp** (`Ctrl + O`) hoặc thả tệp vào cửa sổ: `.freeink`, PDF, DOCX, PNG, JPG, WebP, GIF. Bấm đúp vào tệp `.freeink` cũng mở được. Với PDF, bấm chuột phải rồi chọn **Mở bằng ▸ FreeInk**.
- **PDF:** viết thẳng lên trang. Trang gốc giữ nguyên chất lượng khi xuất. Nếu PDF có mật khẩu, FreeInk sẽ hỏi. Ghi chú giữ một bản sao không còn mật khẩu. PDF trên 300 MB chưa mở được.
- **Chừa chỗ để giải trong PDF:** chọn **Văn bản**, bấm vào cuối câu hỏi rồi bấm `Enter`. Mỗi lần bấm thêm một dòng trống, phần bên dưới và nét viết ở đó dời xuống, hết chỗ thì sang một trang thêm ngay sau. `Delete` hoặc `Backspace` bỏ bớt một dòng (dòng đã có nét viết thì giữ lại). Gõ nhiều dòng vào đó thì phần bên dưới tự dời thêm. Dùng mũi tên lên xuống để đổi chỗ, `Ctrl + Z` để hoàn tác. Khi xuất, chữ và hình của PDF vẫn là bản gốc. Chưa sửa được chữ có sẵn trong PDF.
- **Word (.docx):** mở ra thành một ghi chú sửa được, đúng bố cục trang. Xem mục bên dưới.
- **Ảnh:** dán bằng `Ctrl + V`, chọn tệp hoặc thả vào trang.

**Sửa tệp Word**

- **Viết và vẽ** trên trang bằng mọi công cụ như trong ghi chú: bút, bút đánh dấu, tẩy, khoanh chọn, hình dạng, thước. Nét là một phần của tài liệu: khi bạn thêm chữ phía trên, nét đi theo đoạn văn của nó. Word mở ra vẫn thấy và sửa được các nét này, và FreeInk sửa được nét vẽ từ Word.
- **Sửa chữ:** chọn công cụ **Văn bản** (`T`) rồi bấm vào chữ, kể cả trong bảng. Thanh công cụ có đậm, nghiêng, gạch chân, căn lề, phông, cỡ chữ và màu (`Ctrl + B`, `Ctrl + I`, `Ctrl + U`). Hoàn tác dùng chung cho chữ và nét.
- **Lưu:** tệp Word nằm trong danh sách ghi chú và tự lưu ở đó. Tệp `.docx` gốc chỉ thay đổi khi bạn bấm `Ctrl + S`; nếu tệp đang mở trong Word thì phải đóng ở Word trước. Nếu tệp gốc đã bị chương trình khác sửa, bản đó được giữ lại thành một ghi chú riêng. Bảng **Lưu** còn lưu được thành tệp `.freeink` hoặc tệp Word khác.
- **Chưa sửa được ở đây:** đoạn có theo dõi thay đổi và vài loại trường. Chữ ở đó bị khóa nhưng vẫn viết lên được. Phần nào FreeInk không hiểu thì giữ nguyên khi lưu. Để chèn ảnh, in hoặc xuất PDF, hãy lưu tệp `.docx` rồi mở bằng Word.
- Tệp mà FreeInk không mở để sửa được sẽ thành một ghi chú có chữ và ảnh của tệp, còn tệp gốc không đổi.

### 4. Lưu, xuất, in

- **Lưu ▸ Lưu thành tệp .freeink…** (`Ctrl + Shift + S`): tệp sửa được, để giữ hoặc chuyển sang máy khác. Sau đó `Ctrl + S` ghi lại vào chính tệp đó.
- **Lưu ▸ Sao lưu tất cả ghi chú…:** mọi ghi chú trong một tệp. Hãy làm việc này trước khi gỡ FreeInk hoặc đổi máy.
- **Xuất tệp** (`Ctrl + E`): PDF (nét luôn sắc, trang PDF gốc giữ nguyên), PNG hoặc JPG.
- **Lưu ▸ In…** (`Ctrl + P`): xem trước từng trang trên giấy, rồi chọn máy in, trang cần in, số bản, khổ giấy, màu và in hai mặt. **Cài đặt máy in…** mở những phần còn lại của máy in, như khay giấy. Nếu máy in chỉ in được một mặt, FreeInk in mặt trước trước, rồi chỉ cách đặt lại giấy để in mặt sau. Trên Mac, cửa sổ in của hệ thống sẽ mở. Mỗi trang tự vừa khổ giấy, trang ngang tự xoay.

### 5. Tệp liên kết và khôi phục

FreeInk tự lưu vào thư viện trên máy. Với một ghi chú đã liên kết, nhấn `Ctrl + S` để ghi thay đổi vào tệp trước khi chép sang máy khác. Nếu bạn chỉnh tệp trên máy khác, mở lại tệp để đọc thay đổi. Khi bản trên máy còn thay đổi chưa ghi ra tệp, FreeInk vẫn hiện bản trên máy. Nếu sau đó bạn nhấn `Ctrl + S`, bản của bạn được ghi vào tệp, còn bản từ máy kia nằm trong danh sách thành một ghi chú riêng, tên có thêm “(bản khác)”.

FreeInk tự sao lưu mọi ghi chú mỗi ngày một lần khi ứng dụng đang mở và giữ tối đa ba bản. Nếu các bản sao chiếm tổng cộng hơn 1 GB, FreeInk chỉ giữ hai bản. Nếu thư viện bị hỏng hoặc tệp của nó bị mất, FreeInk tự mở bản tốt mới nhất. Tệp hỏng vẫn được giữ lại.

Các bản này nằm trên cùng máy. Để ghi chú vẫn còn khi ổ đĩa hỏng, bấm **Lưu ▸ Sao lưu tự động…**, rồi **Chọn thư mục…** trên ổ USB hoặc trong thư mục đám mây. FreeInk sẽ chép thêm mỗi bản sao vào đó. Nếu ổ USB chưa cắm, FreeInk báo một lần rồi thử lại mỗi giờ.

Để khôi phục, dùng **Nhập tệp** và chọn bản sao lưu thư viện hoặc một bản sao lưu tự động (`.db`). FreeInk thêm các ghi chú vào danh sách hiện có. Ghi chú không đọc được sẽ bị bỏ qua và FreeInk báo số lượng, giống như khi sao lưu mọi ghi chú. Nhập cùng một bản sao nhiều lần có thể tạo ghi chú trùng. Nếu báo lưu thất bại, hãy lưu ghi chú đang mở thành tệp riêng trước khi thoát.

### 6. Cập nhật

FreeInk tự tìm bản mới, tải về và cài khi bạn đóng ứng dụng, hoặc ngay khi bấm **Khởi động lại để cập nhật**. Nút trên thanh trên cùng cho biết đã tải bao nhiêu. Để tìm ngay, chọn **••• ▸ Kiểm tra cập nhật**. Nếu bản mới không chạy được trên máy của bạn, lần mở sau FreeInk tự quay về bản trước.

Trên Windows, gỡ FreeInk trong **Cài đặt ▸ Ứng dụng**. Ghi chú vẫn còn trên máy và hiện lại khi cài lại.

Nếu đang dùng FreeInk cho Windows 1.0.1 trở về trước, bấm **Cập nhật** trong ứng dụng cũ. Nếu đã cài bằng MSI, đóng ứng dụng rồi cài MSI mới. Trên Mac dùng chip Apple, sao lưu trong ứng dụng cũ rồi mở bản sao ở bản mới. Mac Intel vẫn dùng [1.0.1](https://github.com/huythedev/freeink/releases/tag/v1.0.1).

### Phím tắt

| Chức năng | Phím |
|---|---|
| Bút mực / Bút chì / Đánh dấu | `P` hoặc `B` / `K` / `H` |
| Tẩy / Tẩy từng phần | `E` / `Shift + E` |
| Khoanh chọn / Hình dạng / Văn bản / Di chuyển | `L` / `S` / `T` / `V` |
| Bật / tắt thước | `R` |
| Nét mảnh hơn / dày hơn | `[` / `]` |
| Kéo trang | Giữ `Space` |
| Phóng to / Thu nhỏ / 100% | `Ctrl + +` / `Ctrl + −` / `Ctrl + 0` |
| Trang trước / Trang sau | `Page Up` / `Page Down` |
| Trang đầu / Trang cuối | `Home` / `End` |
| Lưu / Lưu thành tệp | `Ctrl + S` / `Ctrl + Shift + S` |
| Mở tệp / Xuất / In | `Ctrl + O` / `Ctrl + E` / `Ctrl + P` |
| Hoàn tác / Làm lại | `Ctrl + Z` / `Ctrl + Shift + Z` |
| Chọn tất cả / Nhân bản / Xóa | `Ctrl + A` / `Ctrl + D` / `Delete` |
| Sao chép / Cắt / Dán | `Ctrl + C` / `Ctrl + X` / `Ctrl + V` |
| Bỏ chọn | `Esc` |
| Chừa chỗ trống trong PDF / Bớt lại (công cụ Văn bản) | `Enter` / `Delete` |
| Đậm / Nghiêng / Gạch chân trong tệp Word | `Ctrl + B` / `Ctrl + I` / `Ctrl + U` |
| Nhập xong văn bản | `Ctrl + Enter` |
| Ghi chú mới | `Ctrl + N` |

## English

This guide covers **FreeInk 1.12.1**. On a Mac, use `Cmd` (⌘) instead of `Ctrl`.

**First launch** — On Windows 10/11 x64, run the installer ending in `-setup.exe`. It needs no administrator rights. To use FreeInk without installing it, open the file ending in `-rust-windows-x64.exe`. On a Mac with Apple silicon, install the `.pkg`. The files are currently unsigned. If you already have notes in an older app, [check the upgrade instructions](https://huythedev.com/freeink/upgrade.html?lang=en) first.

**Feature tour** — Press **?** at the lower left, or **•••** ▸ **Feature tour**. FreeInk lights up one part of the window after the other and tells what it does. Press **Next** or `Enter` to go on and `Esc` to stop.

### 1. Notes and pages

- **+ New note** (`Ctrl + N`): give it a name and choose the paper.
- Search for a note by title in the left sidebar. Use **•••** next to it to rename, duplicate, export or delete it. The button next to the logo hides and shows the list.
- Scroll on after the last page to add a new one with the same paper. An empty last page adds none, and **Undo** removes the new page.
- Use the bottom bar to turn pages, **Add page**, change **Paper**, zoom or **Fit** the whole page.
- The **•••** menu at the top right has the light and dark theme, the language, ink smoothing, pen pressure, and duplicating or deleting a page.
- Notes save themselves on this device about a second after you stop writing. There is no account, no server and no cloud sync.

### 2. Write and draw

- **Pen, pencil, highlighter and text** each remember their own color and width. Click **+** next to the colors for any other color.
- **Highlight along the text:** draw over the text of a PDF, a Word file or a text that you typed, and the color covers whole words. A tap marks one word. Where there is no text, as on an empty page or a scan, the highlighter draws as usual. Click **Highlighter** once more to choose **Along the text** or **Freely**. In a Word file, mark the same words again in the same color to take it away.
- **Pen pressure:** press harder for a wider line. Turn it off in the **•••** menu for lines of one width.
- **Eraser** — The *Object eraser* removes a whole stroke. The *Pixel eraser* removes only what it touches. If it cuts a stroke in two, you can select or erase either piece. You can also use the eraser end of a pen.
- **Shapes:** line, arrow, rectangle, ellipse, triangle. **Ruler:** the pen draws straight lines, and pressure still changes their width.
- **Text:** click the page to type, click existing text to edit it. Drag its frame, or the text itself, to move it. The handles at the corners change the size of the letters, those at the sides the length of the lines. Finish with `Esc`, `Ctrl + Enter` or a click elsewhere. `Ctrl + V` also pastes text from other apps. Choose the font in the toolbar; every font of your computer is there.
- **Lasso:** draw around things or click one, then drag to move. Drag a corner to resize, with `Shift` to change the proportions. A color or width from the toolbar is given to what is selected. Another click on a text edits it. The small bar above brings them to the front or back, copies, duplicates or deletes. `Ctrl + C` or `Ctrl + X`, then `Ctrl + V` takes them to another page or note, where you can still edit them. Other apps get a picture.
- Scroll to move, `Ctrl` + scroll to zoom, hold `Space` to drag the page. On a touch screen, two fingers move and zoom the page. On a touchpad, pinch to zoom.

### 3. Open files and add pictures

- **Import** (`Ctrl + O`), or drop files on the window: `.freeink`, PDF, DOCX, PNG, JPG, WebP, GIF. You can also double-click a `.freeink` file, or right-click a PDF and choose **Open with ▸ FreeInk**.
- **PDF:** write right on its pages. They keep their full quality when you export. If a PDF has a password, FreeInk asks for it. The note keeps a copy without the password. PDFs over 300 MB cannot be opened yet.
- **Room for your answers in a PDF:** choose **Text**, click at the end of a question and press `Enter`. Each press adds one blank line. What is below moves down with its ink, and goes to an extra page right behind when there is no space left. `Delete` or `Backspace` takes a line away (one with ink on it stays). When you type several lines there, what is below moves further down. The up and down arrows move to other lines, and `Ctrl + Z` undoes. Exports keep the original text and graphics of the PDF. The words of the PDF itself cannot be changed yet.
- **Word (.docx):** opens as a note that you can edit, with its page layout. See below.
- **Pictures:** paste with `Ctrl + V`, choose a file, or drop it on the page.

**Edit Word files**

- **Write and draw** on the pages with all tools you know from notes: pens, highlighter, erasers, lasso, shapes and ruler. Ink is a part of the document: when you add text above it, it moves with its paragraph. Word shows this ink and can edit it, and FreeInk can edit ink drawn in Word.
- **Edit text:** choose the **Text** tool (`T`) and click in the text, also in tables. The toolbar has bold, italic, underline, alignment, font, size and color (`Ctrl + B`, `Ctrl + I`, `Ctrl + U`). Undo works across text and ink.
- **Save:** a Word file is in your list of notes and saves itself there. The `.docx` changes only when you press `Ctrl + S`; if it is open in Word, close it there first. If another program changed the `.docx`, that version is kept as a note of its own. The **Save** menu can also save it as a `.freeink` file or as another Word file.
- **Not editable here yet:** paragraphs with tracked changes and some kinds of fields. Their text is locked, but you can write on them. Whatever FreeInk does not understand stays as it is when you save. To insert pictures, print or export to PDF, save the `.docx` and open it in Word.
- A file that FreeInk cannot open for editing becomes a note with its text and pictures. The file itself does not change.

### 4. Save, export, print

- **Save ▸ Save to .freeink file…** (`Ctrl + Shift + S`): an editable file to keep or take to another computer. After that, `Ctrl + S` writes to the same file.
- **Save ▸ Back up all notes…:** every note in one file. Do this before you remove FreeInk or change computers.
- **Export** (`Ctrl + E`): PDF (ink stays sharp, original PDF pages stay as they are), PNG or JPG.
- **Save ▸ Print…** (`Ctrl + P`): see the pages on their paper, and choose the printer, the pages, the copies, the paper size, color and both sides. **Printer settings…** opens everything else that your printer can do, such as its trays. If your printer prints one side only, FreeInk prints the fronts first and then tells how to put the paper back for the other sides. On a Mac, the print window of the system opens. Each page fits the paper, and wide pages turn by themselves.

### 5. Linked files and recovery

Autosave updates your local library. For a linked note, press `Ctrl + S` before copying the file to another computer. Reopen the file to see changes made elsewhere. If you also have local edits waiting to be written, FreeInk keeps showing those. When you then press `Ctrl + S`, your version goes into the file, and the version from the other computer stays in your list as a note of its own, with “(other version)” in its name.

FreeInk copies all notes once a day while it is open and keeps up to three copies, or two if they take more than 1 GB together. If the library is damaged or its file is gone, FreeInk opens the newest good copy by itself. It keeps a damaged file.

These copies are on the same computer. To keep your notes when its disk breaks, choose **Save ▸ Automatic backup…** and then **Choose folder…** on a USB drive or in a cloud folder. FreeInk also puts each copy there. If the drive is not connected, FreeInk tells you once and tries again every hour.

To restore a library, choose **Import** and open the backup or an automatic copy (`.db`). FreeInk adds the notes to your existing list. It leaves out notes that it cannot read and tells you how many, as **Back up all notes…** does. Importing the same backup twice can create duplicates. If saving fails, save a separate file for the open note before quitting.

### 6. Updates

FreeInk looks for a new version by itself, downloads it, and installs it when you close the app, or at once with **Restart to update**. A button in the top bar shows how far the download is. To look at once, choose **••• ▸ Check for updates**. If a new version does not run on your computer, the next start brings the one before it back.

On Windows, remove FreeInk in **Settings ▸ Apps**. Your notes stay on the computer and come back when you install it again.

On Windows with FreeInk 1.0.1 or earlier, use **Updates** in the old app. For an MSI installation, close the app and install the new MSI. On Apple silicon, back up in the old app and open the backup in the new one. Intel Macs stay on [1.0.1](https://github.com/huythedev/freeink/releases/tag/v1.0.1).

### Keyboard shortcuts

| What | Keys |
|---|---|
| Pen / Pencil / Highlighter | `P` or `B` / `K` / `H` |
| Eraser / Pixel eraser | `E` / `Shift + E` |
| Lasso / Shapes / Text / Pan | `L` / `S` / `T` / `V` |
| Ruler on / off | `R` |
| Thinner / Thicker | `[` / `]` |
| Drag the page | Hold `Space` |
| Zoom in / Zoom out / 100% | `Ctrl + +` / `Ctrl + −` / `Ctrl + 0` |
| Previous / Next page | `Page Up` / `Page Down` |
| First / Last page | `Home` / `End` |
| Save / Save to a file | `Ctrl + S` / `Ctrl + Shift + S` |
| Open / Export / Print | `Ctrl + O` / `Ctrl + E` / `Ctrl + P` |
| Undo / Redo | `Ctrl + Z` / `Ctrl + Shift + Z` |
| Select all / Duplicate / Delete | `Ctrl + A` / `Ctrl + D` / `Delete` |
| Copy / Cut / Paste | `Ctrl + C` / `Ctrl + X` / `Ctrl + V` |
| Deselect | `Esc` |
| Leave room in a PDF / Take it back (Text tool) | `Enter` / `Delete` |
| Bold / Italic / Underline in a Word file | `Ctrl + B` / `Ctrl + I` / `Ctrl + U` |
| Finish typing | `Ctrl + Enter` |
| New note | `Ctrl + N` |
