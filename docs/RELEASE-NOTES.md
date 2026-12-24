# FreeInk 1.12.0

[Tiếng Việt](#tiếng-việt) · [All versions](https://huythedev.com/freeink/changelog.html) · [Upgrade guide](https://huythedev.com/freeink/upgrade.html)

## Keep writing, page after page

- Scroll on after the last page and a new one with the same paper is there. An empty last page adds no more, and **Undo** takes the new page away.

## Fixed

- **Windows:** the window could open with its bottom bar behind the taskbar, most of all on screens at 125%. It now fills the space above the taskbar at every scale, and no longer flickers at the start.
- **••• menu:** the empty line below **Clear page** was **Delete page**, which a note with a single page cannot use. It is now gray instead of invisible. In a low window, the menu scrolls.
- **Word:** letters that few fonts have, such as signs in a text box, no longer go missing.

## Faster

- **Pixel eraser:** lifting it on a page full of ink took up to a second. That is now seven times as fast, and so are undo and the lasso on such pages.

Good to know: FreeInk 1.10.0 and older show texts in the usual font. Highlights look the same there. If you come from 1.7.0 or older, install 1.12.0 on every computer you use: versions before 1.8.0 show Word notes as blank pages, and PDF pages without the added room.

## Which download?

| Your setup | What to do |
| --- | --- |
| New on Windows 10/11 x64 | Install `FreeInk-1.12.0-setup.exe`. |
| Windows, without installing | Open `FreeInk-1.12.0-rust-windows-x64.exe` directly. |
| FreeInk 1.0.1 or older on Windows | Choose **Updates → Download update → Restart to update** in the old app to copy your notes. |
| Old Windows MSI installation | Close FreeInk and install `FreeInk-1.4.0-x64.msi`. It then updates itself. |
| Apple silicon Mac | Back up any old notes, install `FreeInk-1.12.0-rust-macos-arm64.pkg` and open your backup. |
| Intel Mac | Use the [1.0.1 universal build](https://github.com/huythedev/freeink/releases/tag/v1.0.1). |
| Native 1.0.2 or newer | Check **••• → Updates** or wait for the automatic update. |

The files are unsigned, so you may see a first-launch warning. FreeInk cannot open PDFs over 300 MB. PDF text export does not support emoji.

## Tiếng Việt

**Viết hết trang này sang trang khác**

- Cuộn tiếp khi đã hết trang cuối là có ngay trang mới cùng loại giấy. Trang cuối còn trống thì không thêm nữa. **Hoàn tác** bỏ trang vừa thêm.

**Đã sửa**

- **Windows:** lúc mở, thanh dưới của cửa sổ có thể bị thanh tác vụ che, nhất là khi màn hình để 125%. Giờ cửa sổ luôn nằm trọn phía trên thanh tác vụ ở mọi mức phóng, và không còn nháy khi mở.
- **Menu •••:** dòng trống dưới **Xóa nội dung trang** là mục **Xóa trang**, không dùng được khi ghi chú chỉ có một trang. Giờ mục này hiện mờ thay vì biến mất. Cửa sổ thấp thì menu cuộn được.
- **Word:** các chữ ít phông có, ví dụ ký hiệu trong khung chữ, không còn bị mất.

**Nhanh hơn**

- **Tẩy từng phần:** trên trang dày nét, mỗi lần nhấc tẩy từng mất tới một giây. Giờ nhanh hơn khoảng bảy lần, hoàn tác và lasso trên trang đó cũng vậy.

Cần biết: FreeInk 1.10.0 trở về trước hiện chữ bằng phông thường. Phần đánh dấu thì vẫn hiện đúng. Nếu bạn đang dùng 1.7.0 trở về trước, hãy cài 1.12.0 trên mọi máy bạn dùng: các bản trước 1.8.0 hiện ghi chú Word thành trang trắng, và hiện trang PDF mà không có chỗ trống đã thêm.

[Tải FreeInk](https://huythedev.com/freeink/?lang=vi#download) · [Chuyển ghi chú từ bản cũ](https://huythedev.com/freeink/upgrade.html?lang=vi) · [Hướng dẫn sử dụng](https://huythedev.com/freeink/guide.html?lang=vi)

Các tệp hiện chưa ký số. FreeInk chưa mở được PDF lớn hơn 300 MB. Xuất chữ sang PDF chưa hỗ trợ emoji.
