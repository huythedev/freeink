use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Vi,
}

impl Language {
    pub fn code(self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Vi => "vi",
        }
    }

    pub fn from_code(code: &str) -> Self {
        if code.eq_ignore_ascii_case("vi") {
            Language::Vi
        } else {
            Language::En
        }
    }
}

pub fn tr(lang: Language, key: &str) -> String {
    if lang == Language::En {
        return key.to_string();
    }
    let mapped = match key {
        "My notes" => "Ghi chú của tôi",
        "New note" => "Ghi chú mới",
        "Search notes…" => "Tìm ghi chú…",
        "No matching notes" => "Không có ghi chú phù hợp",
        "Saved locally on this device" => "Được lưu trên thiết bị này",
        "Untitled note" => "Ghi chú chưa đặt tên",
        "Unsaved" => "Chưa lưu",
        "Delete this note permanently?" => "Xóa vĩnh viễn ghi chú này?",
        "page" | "pages" => "trang",
        "Page" => "Trang",
        "Previous page" => "Trang trước",
        "Next page" => "Trang sau",
        "Zoom in" => "Phóng to",
        "Zoom out" => "Thu nhỏ",
        "Eraser" => "Tẩy",
        "Saved" => "Đã lưu",
        "Saving…" => "Đang lưu…",
        "Save failed" => "Lưu thất bại",
        "Save" => "Lưu",
        "Save now" => "Lưu ngay",
        "Save to .freeink file…" => "Lưu thành tệp .freeink…",
        "Save a copy as…" => "Lưu bản sao mới…",
        "Show in folder" => "Mở thư mục",
        "Open" => "Mở tệp",
        "Stop saving to this file" => "Ngừng lưu vào tệp này",
        "Open .freeink file…" => "Mở tệp .freeink…",
        "Back up all notes…" => "Sao lưu tất cả ghi chú…",
        "Automatic backup…" => "Sao lưu tự động…",
        "Automatic backup" => "Sao lưu tự động",
        "FreeInk copies all notes once a day and keeps up to three copies. If your notes are damaged, it opens the newest good copy." => {
            "FreeInk sao lưu mọi ghi chú mỗi ngày một lần và giữ tối đa ba bản. Nếu ghi chú bị hỏng, FreeInk mở bản tốt mới nhất."
        }
        "On this computer" => "Trên máy này",
        "In a second folder" => "Ở thư mục thứ hai",
        "Newest copy: {day}" => "Bản mới nhất: {day}",
        "No copy yet" => "Chưa có bản nào",
        "Choose a USB drive or a cloud folder, so that your notes survive a broken disk." => {
            "Chọn ổ USB hoặc thư mục đám mây để ghi chú vẫn còn khi ổ đĩa hỏng."
        }
        "Choose folder…" => "Chọn thư mục…",
        "Change folder…" => "Đổi thư mục…",
        "Stop using it" => "Ngừng dùng",
        "Could not use this folder" => "Không dùng được thư mục này",
        "The automatic backup failed" => "Sao lưu tự động thất bại",
        "The backup to the second folder failed" => "Sao lưu vào thư mục thứ hai thất bại",
        "The folder cannot be reached" => "Không mở được thư mục",
        "Unsupported folder name" => "Tên thư mục không được hỗ trợ",
        "Your notes were damaged, so FreeInk opened its backup of {day}. The damaged file was kept." => {
            "Kho ghi chú bị hỏng nên FreeInk đã mở bản sao lưu ngày {day}. Tệp hỏng vẫn được giữ lại."
        }
        "The file with your notes was lost, so FreeInk opened its backup of {day}." => {
            "Tệp kho ghi chú bị mất nên FreeInk đã mở bản sao lưu ngày {day}."
        }
        "The file with your notes was lost, and no backup with notes could be opened." => {
            "Tệp kho ghi chú bị mất, và không mở được bản sao lưu nào có ghi chú."
        }
        "There may be a good one in {folder}: connect its drive, choose Import and open the newest one. New backups do not go there any more." => {
            "Có thể còn bản tốt trong {folder}: hãy cắm ổ đĩa đó, chọn Nhập tệp và mở bản mới nhất. Bản sao lưu mới không còn được chép vào đó nữa."
        }
        "Import" => "Nhập tệp",
        "Export" => "Xuất tệp",
        "Export note" => "Xuất ghi chú",
        "Export PDF" => "Xuất PDF",
        "Export PNG" => "Xuất PNG",
        "Export JPG" => "Xuất JPG",
        "Save .freeink" => "Lưu .freeink",
        "Save backup" => "Lưu bản sao lưu",
        "Copy image" => "Sao chép ảnh",
        "Cancel" => "Hủy",
        "Close" => "Đóng",
        "Create note" => "Tạo ghi chú",
        "Rename" => "Đổi tên",
        "Damaged" => "Hỏng",
        "Delete" => "Xóa",
        "Duplicate" => "Nhân bản",
        "Add page" => "Thêm trang",
        "Delete page" => "Xóa trang",
        "Clear page" => "Xóa nội dung trang",
        "Duplicate page" => "Nhân bản trang",
        "Pen" => "Bút mực",
        "Pencil" => "Bút chì",
        "Highlighter" => "Bút đánh dấu",
        "Object eraser" => "Xóa đối tượng",
        "Pixel eraser" => "Tẩy từng phần",
        "Lasso" => "Khoanh chọn",
        "Shapes" => "Hình dạng",
        "Text" => "Văn bản",
        "Pan" => "Di chuyển",
        "Ruler" => "Thước",
        "Ruler: draw straight lines" => "Thước: vẽ đường thẳng",
        "Paper" => "Giấy",
        "Width" => "Độ dày",
        "Size" => "Cỡ chữ",
        "Ink smoothing" => "Làm mượt nét",
        "Natural" => "Tự nhiên",
        "To front" => "Lên trên cùng",
        "To back" => "Xuống dưới cùng",
        "Image inserted" => "Đã chèn ảnh",
        "There is nothing to paste" => "Không có gì để dán",
        "Drop files to open or insert them" => "Thả tệp để mở hoặc chèn",
        "Pen pressure" => "Lực nhấn bút",
        "Off draws every stroke at one width" => "Tắt để mọi nét có cùng một độ dày",
        "Smooth" => "Mượt cao",
        "Off" => "Tắt",
        "Ruled paper" => "Giấy kẻ dòng",
        "Blank paper" => "Giấy trắng",
        "Graph paper" => "Giấy ô vuông",
        "Dot grid" => "Giấy chấm",
        "Blackboard" => "Bảng đen",
        "Music staff" => "Khuông nhạc",
        "Apply to all pages" => "Áp dụng cho mọi trang",
        "File name" => "Tên tệp",
        "Pages" => "Trang xuất",
        "All pages" => "Tất cả trang",
        "Current page" => "Trang hiện tại",
        "Custom range" => "Chọn trang",
        "Include paper lines & background" => "Bao gồm mẫu giấy và nền",
        "Format" => "Định dạng",
        "Resolution" => "Độ phân giải",
        "Background" => "Nền trang",
        "Paper style" => "Theo mẫu giấy",
        "White" => "Trắng",
        "Transparent" => "Trong suốt",
        "Current note (.freeink)" => "Ghi chú hiện tại (.freeink)",
        "All notes backup" => "Sao lưu tất cả ghi chú",
        "Pen / Pencil / Highlighter" => "Bút mực / Bút chì / Bút đánh dấu",
        "Eraser / Pixel eraser" => "Tẩy / Tẩy từng phần",
        "Lasso / Shapes / Text / Pan" => "Khoanh chọn / Hình dạng / Văn bản / Di chuyển",
        "Pan canvas" => "Di chuyển trang",
        "Save as .freeink" => "Lưu thành tệp .freeink",
        "Open .freeink / PDF / DOCX / Image" => "Mở tệp .freeink / PDF / DOCX / Ảnh",
        "PDF opened, the original file stays as it is" => "Đã mở PDF, tệp gốc được giữ nguyên",
        "Protected PDF" => "PDF có mật khẩu",
        "\"{file}\" opens only with its password." => "Cần mật khẩu để mở \"{file}\".",
        "Password" => "Mật khẩu",
        "This password is wrong." => "Mật khẩu không đúng.",
        "The note keeps a copy of the PDF without the password." => {
            "Ghi chú giữ một bản sao của PDF không còn mật khẩu."
        }
        "This PDF is protected with a password" => "PDF này được bảo vệ bằng mật khẩu",
        "This PDF is damaged or not supported" => "PDF này bị hỏng hoặc không được hỗ trợ",
        "This PDF is damaged. Print it to a new PDF and open that one." => "PDF này bị hỏng. Hãy in nó ra một PDF mới rồi mở tệp mới đó.",
        "This PDF has no pages" => "PDF này không có trang nào",
        "Export dialog" => "Xuất ghi chú",
        "Print" => "In",
        "Print…" => "In…",
        "Printing…" => "Đang in…",
        "Sent to the printer" => "Đã gửi tới máy in",
        "Could not print: {error}" => "Không in được: {error}",
        "The print job stopped" => "Việc in bị dừng giữa chừng",
        "Font" => "Phông chữ",
        "Usual font" => "Phông thường dùng",
        "Search fonts…" => "Tìm phông chữ…",
        "Without Vietnamese letters" => "Thiếu chữ tiếng Việt",
        "Along the text" => "Theo chữ",
        "Freely" => "Tự do",
        "Highlighter: along the text" => "Bút đánh dấu: theo chữ",
        "Printer" => "Máy in",
        "Looking for printers…" => "Đang tìm máy in…",
        "Printer settings…" => "Cài đặt máy in…",
        "System print window…" => "Cửa sổ in của hệ thống…",
        "This printer asks for a password. Use the print window of the system" => {
            "Máy in này đòi mật khẩu. Hãy dùng cửa sổ in của hệ thống"
        }
        "Pages to print" => "Trang cần in",
        "All" => "Tất cả",
        "This page" => "Trang này",
        "Choose" => "Tự chọn",
        "Copies" => "Số bản",
        "One copy more" => "Thêm một bản",
        "One copy less" => "Bớt một bản",
        "Paper size" => "Khổ giấy",
        "Color" => "Màu",
        "In color" => "In màu",
        "Black and white" => "Đen trắng",
        "Print on both sides" => "In hai mặt",
        "No" => "Không",
        "Like a book" => "Lật như sách",
        "Like a calendar" => "Lật như lịch",
        "This printer prints one side at a time. FreeInk prints the front sides, then shows how to put the sheets back for the others." => {
            "Máy in này mỗi lần chỉ in một mặt. FreeInk in các mặt trước, rồi chỉ cách đặt giấy lại để in mặt sau."
        }
        "Turn the sheets over" => "Lật giấy để in mặt sau",
        "1. Wait until all sheets have come out." => "1. Chờ máy in ra hết giấy.",
        "2. Put the stack back so that the empty sides get printed. The edge that came out first goes in first again." => {
            "2. Đặt cả xấp giấy lại vào máy sao cho mặt trống được in. Cạnh nào ra trước thì lại cho vào trước."
        }
        "3. Look at the sheet on top of the stack. Which page is printed on it?" => {
            "3. Nhìn tờ nằm trên cùng của xấp giấy. Tờ đó đã in trang nào?"
        }
        "The first one: page {page}" => "Trang đầu: trang {page}",
        "The last one: page {page}" => "Trang cuối: trang {page}",
        "Not sure how your printer takes the paper? Try it with two sheets first." => {
            "Chưa rõ máy in lấy giấy kiểu nào? Hãy thử trước với hai tờ."
        }
        "Print the back sides" => "In mặt sau",
        "Sheets of paper: {count}" => "Số tờ giấy: {count}",
        "No printer is set up" => "Chưa cài máy in nào",
        "Undo / Redo" => "Hoàn tác / Làm lại",
        "Delete selection" => "Xóa phần đã chọn",
        "Image (PNG/JPG)" => "Ảnh (PNG/JPG)",
        "Keyboard shortcuts" => "Phím tắt",
        "Help" => "Trợ giúp",
        "Show me around" => "Chỉ tôi cách dùng",
        "FreeInk points at each button and says what it does." => "FreeInk chỉ từng nút và nói nút đó để làm gì.",
        "How do I…?" => "Tôi muốn làm một việc",
        "Writing, printing, space for answers: step by step, in your browser." => "Viết, in, chừa chỗ giải bài: hướng dẫn từng bước, mở trong trình duyệt.",
        "Something does not work" => "Có gì đó không chạy",
        "The pen, a lost note, the printer: what to do, in your browser." => "Bút, máy in, mất ghi chú: cách xử lý, mở trong trình duyệt.",
        "Write to the developer" => "Nhắn cho người làm app",
        "Ask a question, report a problem or share an idea." => "Hỏi cách dùng, báo lỗi hay góp ý đều được.",
        "Faster ways for those who like keys." => "Làm nhanh hơn bằng bàn phím.",
        "Open {page} in your browser" => "Hãy mở {page} trong trình duyệt",
        "Stuck? Click Help" => "Gặp khó? Bấm Trợ giúp",
        "Steps for everything, answers to common problems, and a way to write to the developer. You can also see this tour again." => "Có hướng dẫn từng bước, cách xử lý sự cố thường gặp và chỗ nhắn cho người làm app. Bạn cũng xem lại được phần giới thiệu này.",
        "Welcome to FreeInk" => "Chào mừng đến với FreeInk",
        "Your ideas, in your own handwriting." => "Ý tưởng của bạn, bằng nét chữ của bạn.",
        "Write here with the pen. FreeInk saves by itself.\nClick “+ New note” on the left for fresh paper.\nStuck? Click “Help” at the lower left." => "Dùng bút viết thử vào đây. FreeInk tự lưu.\nBấm “+ Ghi chú mới” ở bên trái để có giấy mới.\nGặp khó? Bấm “Trợ giúp” ở góc dưới bên trái.",
        "Tools" => "Công cụ",
        "Edit" => "Chỉnh sửa",
        "Text tool" => "Công cụ Văn bản",
        "Files" => "Tệp",
        "Deselect" => "Bỏ chọn",
        "Leave room in a PDF / Take it back" => "Chừa chỗ trống trong PDF / Bớt lại",
        "Bold / Italic / Underline (Word)" => "Đậm / Nghiêng / Gạch chân (Word)",
        "Skip" => "Bỏ qua",
        "Next" => "Tiếp",
        "Back" => "Quay lại",
        "Start writing" => "Bắt đầu viết",
        "Write on the page" => "Viết lên trang",
        "Write with the pen: press harder for a wider line. Two fingers, or the wheel with Ctrl, move and zoom the page. Hold Space to drag it." => "Viết bằng bút: nhấn mạnh hơn thì nét đậm hơn. Dùng hai ngón tay, hoặc Ctrl và con lăn chuột, để di chuyển và phóng to trang. Giữ Space để kéo trang.",
        "Pen, pencil and highlighter" => "Bút mực, bút chì và bút đánh dấu",
        "Each one remembers its own color and width. The highlighter follows the text under it, or click it again to draw freely. The keys are P, K and H." => "Mỗi bút nhớ màu và độ dày riêng. Bút đánh dấu tô theo chữ, hoặc bấm lần nữa để vẽ tự do. Phím tắt là P, K và H.",
        "Color and width" => "Màu và độ dày",
        "Press + for any other color. The keys [ and ] make the line thinner or thicker." => "Bấm + để chọn màu bất kỳ. Phím [ và ] làm nét mảnh hơn hoặc dày hơn.",
        "Two erasers" => "Hai loại tẩy",
        "Click the eraser to choose: one removes whole strokes, the other only what it touches. The eraser end of a pen works, too." => "Bấm vào tẩy để chọn: một loại xóa cả nét, loại kia chỉ xóa phần chạm vào. Đầu tẩy của bút cũng dùng được.",
        "Move what you wrote" => "Di chuyển phần đã viết",
        "Draw a loop around ink, text or pictures. Then move, resize, copy or delete them." => "Khoanh một vòng quanh nét viết, chữ hoặc hình ảnh. Sau đó di chuyển, đổi kích thước, sao chép hoặc xóa.",
        "Shapes and straight lines" => "Hình dạng và đường thẳng",
        "Lines, arrows, rectangles, ellipses and triangles. The ruler at the end of this row makes every pen draw straight." => "Đường thẳng, mũi tên, hình chữ nhật, elip và tam giác. Bật thước ở cuối hàng này thì bút nào cũng vẽ thẳng.",
        "Make room to solve homework" => "Chừa chỗ để giải bài",
        "Click a line of a PDF or a Word file with this tool, then press Enter: the text below moves down and leaves space to write by hand. On other pages it types text." => "Chọn công cụ này, bấm vào một dòng trong PDF hoặc tệp Word rồi nhấn Enter: phần chữ bên dưới dời xuống, chừa chỗ để viết tay. Ở trang khác, công cụ này dùng để gõ chữ.",
        "Open your files" => "Mở tệp của bạn",
        "PDFs, Word files, pictures and .freeink notes. You can also drop them on the window. PDFs stay as sharp as the original." => "PDF, tệp Word, hình ảnh và ghi chú .freeink. Có thể kéo thả tệp vào cửa sổ. PDF giữ nguyên độ nét như bản gốc.",
        "Save, print and share" => "Lưu, in và chia sẻ",
        "Notes save themselves. Under Save you can print, keep a file of your own and set up automatic backups. Export makes a PDF in full quality or a picture." => "Ghi chú tự lưu. Trong mục Lưu, bạn có thể in, lưu thành tệp riêng và đặt sao lưu tự động. Xuất tệp tạo PDF giữ nguyên chất lượng hoặc hình ảnh.",
        "Pages and paper" => "Trang và loại giấy",
        "Turn and add pages, choose lined, graph, dotted or music paper, and zoom." => "Lật và thêm trang, chọn giấy kẻ dòng, ô vuông, chấm hoặc khuông nhạc, và phóng to thu nhỏ.",
        "All your notes" => "Tất cả ghi chú",
        "New notes, search and the list are here. The button at the top hides and shows it." => "Tạo ghi chú mới, tìm kiếm và danh sách ghi chú nằm ở đây. Nút phía trên dùng để ẩn hoặc hiện.",
        "Show drawing speed" => "Hiện tốc độ vẽ",
        "Custom color" => "Màu tùy chỉnh",
        "Hex color" => "Mã màu hex",
        "Hue" => "Sắc màu",
        "Saturation" => "Độ bão hòa",
        "Brightness" => "Độ sáng",
        "Page copied to clipboard" => "Đã sao chép ảnh của trang, giờ bạn có thể dán",
        "Note deleted" => "Đã xóa ghi chú",
        "New note created" => "Đã tạo ghi chú mới",
        "Note duplicated" => "Đã nhân bản ghi chú",
        "Editable note imported" => "Đã nhập ghi chú có thể chỉnh sửa",
        "That file will not change any more. The note stays in FreeInk" => {
            "Tệp đó sẽ không thay đổi nữa. Ghi chú vẫn còn trong FreeInk"
        }
        "Undo" => "Hoàn tác",
        "Redo" => "Làm lại",
        "Fit" => "Vừa trang",
        "Options" => "Tùy chọn",
        "Theme" => "Giao diện",
        "System" => "Hệ thống",
        "Light" => "Sáng",
        "Dark" => "Tối",
        "Light mode" => "Chế độ sáng",
        "Dark mode" => "Chế độ tối",
        "Language" => "Ngôn ngữ",
        "Line" => "Đường thẳng",
        "Arrow" => "Mũi tên",
        "Rectangle" => "Hình chữ nhật",
        "Ellipse" => "Hình elip",
        "Triangle" => "Hình tam giác",
        "Type your note…" => "Nhập nội dung…",
        "Press Enter for blank lines here, Delete to remove them" => {
            "Bấm Enter để chừa dòng trống ở đây, Delete để bỏ bớt"
        }
        "Keeps every stroke, shape, text box, image, and eraser mask fully editable." => {
            "Giữ nguyên toàn bộ nét viết, hình vẽ, chữ, ảnh và vùng tẩy để mở sửa lại sau."
        }
        "For a problem: what you did, and what happened. For the pen: which tablet you use." => {
            "Nếu là lỗi: bạn vừa làm gì, và điều gì xảy ra. Lỗi bút thì ghi thêm tên bảng vẽ."
        }
        "Your email, if you want an answer" => "Email của bạn, nếu muốn nhận trả lời",
        "Add the last crashes" => "Gửi kèm nhật ký các lần app bị tắt đột ngột",
        "Can hold file names or a few words of a note" => {
            "Có thể chứa tên tệp hoặc vài chữ trong ghi chú"
        }
        "Show" => "Xem",
        "Also sent: {computer}. Your notes are not." => {
            "Gửi kèm: {computer}. Ghi chú của bạn không được gửi."
        }
        "Send" => "Gửi",
        "Report sent. Thank you!" => "Đã gửi. Cảm ơn bạn!",
        "Check the email address." => "Hãy kiểm tra lại địa chỉ email.",
        "Too many reports. Try again in a minute." => {
            "Bạn gửi hơi nhiều. Hãy thử lại sau một phút."
        }
        "Could not send it. Check the internet connection and try again." => {
            "Chưa gửi được. Hãy kiểm tra mạng rồi thử lại."
        }
        "Could not send it." => "Chưa gửi được.",
        "Checking…" => "Đang kiểm tra…",
        "Downloading…" => "Đang tải…",
        "Installing…" => "Đang cài…",
        "Click to try again" => "Bấm để thử lại",
        "Check for updates" => "Kiểm tra cập nhật",
        "There is a new FreeInk in the Microsoft Store." => "Microsoft Store đã có FreeInk bản mới.",
        "Open the Store to update" => "Mở Store để cập nhật",
        "Restart to update" => "Khởi động lại để cập nhật",
        "You have the latest FreeInk version." => "Bạn đang dùng phiên bản FreeInk mới nhất.",
        "Update ready to install" => "Bản cập nhật đã sẵn sàng cài đặt",
        "Could not open your saved notes. Changes are not being saved; use Save to .freeink file to keep them." => {
            "Không thể mở ghi chú đã lưu. Thay đổi chưa được lưu; hãy dùng Lưu thành tệp .freeink để giữ lại."
        }
        "FreeInk closed by itself while it opened \"{title}\". Another note is open now." => {
            "FreeInk đã tự đóng khi mở \"{title}\". Giờ một ghi chú khác đang mở."
        }
        "{count} damaged notes could not be opened. They were left untouched in the database." => {
            "Không thể mở {count} ghi chú bị hỏng. Chúng vẫn được giữ nguyên trên máy."
        }
        "This note is damaged. It stays untouched in the library." => {
            "Ghi chú này bị hỏng. Nó vẫn được giữ nguyên trong thư viện."
        }
        "The library is damaged" => "Thư viện bị hỏng",
        "The library is damaged. Restart FreeInk to go back to its last good copy." => {
            "Thư viện bị hỏng. Hãy mở lại FreeInk để quay về bản sao tốt gần nhất."
        }
        "{count} damaged notes were left out" => "đã bỏ qua {count} ghi chú bị hỏng",
        "Could not save notes before updating" => "Không thể lưu ghi chú trước khi cập nhật",
        "Saved to {file}" => "Đã lưu vào {file}",
        "Saved to {file}. The other version that was in it is now the note \"{title}\"" => {
            "Đã lưu vào {file}. Bản khác có sẵn trong tệp giờ là ghi chú \"{title}\""
        }
        "other version" => "bản khác",
        "{file} was changed elsewhere, so this is its content now. Undo brings back your pages" => {
            "{file} đã được sửa ở nơi khác, nên đây là nội dung mới của tệp. Hoàn tác để lấy lại các trang của bạn"
        }
        "The file holds something that FreeInk cannot read, so it was not replaced. Use {mod}+Shift+S to save to another file" => {
            "FreeInk không đọc được nội dung trong tệp nên không ghi đè. Hãy dùng {mod}+Shift+S để lưu vào tệp khác"
        }
        "Saved \"{file}\"" => "Đã lưu \"{file}\"",
        "Saved in FreeInk · {mod}+Shift+S to save as .freeink" => "Đã lưu trong FreeInk · {mod}+Shift+S để lưu thành tệp .freeink",
        "Backed up {count} notes" => "Đã sao lưu {count} ghi chú",
        "Backup failed" => "Sao lưu thất bại",
        "Restored {count} notes from backup" => "Đã khôi phục {count} ghi chú từ bản sao lưu",
        "Switched to open note \"{title}\"" => "Đã chuyển sang ghi chú đang mở \"{title}\"",
        "A Word file takes only ink here" => "File Word ở đây chỉ nhận nét mực",
        "If the file is open in Word, close it there first" => "Nếu tệp đang mở trong Word, hãy đóng nó ở đó trước",
        "Save it as a Word file, and export it in Word" => "Hãy lưu thành tệp Word, rồi xuất trong Word",
        "Word file opened as a note" => "Đã mở tệp Word thành một ghi chú",
        "{file} was changed elsewhere, so this is its content now" => "{file} đã bị sửa ở nơi khác nên đây là nội dung mới của nó",
        "Click in the text to type" => "Bấm vào chữ để gõ",
        "Save as another Word file…" => "Lưu thành tệp Word khác…",
        "Bold" => "Đậm",
        "Italic" => "Nghiêng",
        "Underline" => "Gạch chân",
        "Align left" => "Căn trái",
        "Center" => "Căn giữa",
        "Align right" => "Căn phải",
        "Justify" => "Căn đều hai bên",
        "The Word file is damaged" => "Tệp Word bị hỏng",
        "This change cannot be saved in the Word file" => "Thay đổi này không lưu được vào tệp Word",
        "This part of the document cannot be edited here" => "Phần này của tài liệu không sửa được ở đây",
        "The Word engine failed" => "Bộ xử lý Word gặp lỗi",
        "it stopped" => "nó đã dừng",
        "There is no text here that ink could belong to" => "Ở đây không có chữ nào để gắn nét vào",
        "locked text was edited" => "chữ bị khóa đã bị sửa",
        "a table was moved or deleted" => "một bảng đã bị di chuyển hoặc xóa",
        "the saved file has other tables" => "tệp lưu ra có bảng khác",
        "the saved file reads differently" => "tệp lưu ra đọc lại không giống",
        "an object was copied" => "một đối tượng đã bị sao chép",
        "a link was copied" => "một liên kết đã bị sao chép",
        "it is not a normal Word file" => "đây không phải tệp Word thông thường",
        "there is a table in front" => "có một bảng ở phía trước",
        "DOCX imported" => "Đã mở tệp Word",
        "DOCX imported without {count} pictures that FreeInk cannot read" => {
            "Đã mở tệp Word, thiếu {count} hình mà FreeInk không đọc được"
        }
        "Supported: .freeink, .pdf, .docx, PNG, JPG, WebP, GIF" => "Hỗ trợ: .freeink, .pdf, .docx, PNG, JPG, WebP, GIF",
        "Exported \"{file}\"" => "Đã xuất \"{file}\"",
        "Exported {count} images" => "Đã xuất {count} ảnh",
        "Could not draw the page" => "Không thể vẽ trang này",
        "Clipboard copy failed" => "Không sao chép được",
        "FreeInk {version} did not start here. Your previous version is back." => {
            "FreeInk {version} không khởi động được trên máy này. Đã quay về bản trước đó."
        }
        "FreeInk {version} is available" => "Đã có FreeInk {version}",
        "copy" => "bản sao",
        "FreeInk Notebook" => "Ghi chú FreeInk",
        "FreeInk Backup" => "Bản sao lưu FreeInk",
        "FreeInk / PDF / DOCX / Image" => "FreeInk / PDF / DOCX / Ảnh",
        "PDF Document" => "Tài liệu PDF",
        "JPEG Image" => "Ảnh JPEG",
        "PNG Image" => "Ảnh PNG",
        "Black" => "Đen",
        "Red" => "Đỏ",
        "Orange" => "Cam",
        "Green" => "Xanh lá",
        "Blue" => "Xanh dương",
        "Purple" => "Tím",
        "Pink" => "Hồng",
        "Thinner / Thicker" => "Mảnh hơn / Dày hơn",
        "Zoom in / Zoom out / 100%" => "Phóng to / Thu nhỏ / 100%",
        "Previous page / Next page" => "Trang trước / Trang sau",
        "First page / Last page" => "Trang đầu / Trang cuối",
        "Copy" => "Sao chép",
        "Copy / Cut / Paste" => "Sao chép / Cắt / Dán",
        "Copied · {mod}+V to paste" => "Đã sao chép · {mod}+V để dán",
        "Select all / Duplicate" => "Chọn tất cả / Nhân bản",
        "Finish typing" => "Nhập xong văn bản",
        "I/O error" => "Lỗi đọc hoặc ghi tệp",
        "JSON error" => "Lỗi đọc dữ liệu",
        "SQLite error" => "Lỗi cơ sở dữ liệu",
        "Image error" => "Lỗi ảnh",
        "Invalid file" => "Tệp không hợp lệ",
        "Damaged file" => "Tệp bị hỏng",
        "Damaged PDF" => "PDF bị hỏng",
        "No pages available" => "Không có trang nào",
        "Enter at least one page number (e.g. 1-3, 5)" => "Hãy nhập ít nhất một số trang (ví dụ 1-3, 5)",
        "Invalid page range. Use numbers like 1-3, 5" => "Số trang không hợp lệ. Hãy nhập như 1-3, 5",
        "Page numbers must be between 1 and {total}" => "Số trang phải từ 1 đến {total}",
        "Invalid image dimensions" => "Kích thước ảnh không hợp lệ",
        "Invalid note coordinates or dimensions" => "Vị trí hoặc kích thước trong ghi chú không hợp lệ",
        "Invalid note page" => "Trang ghi chú không hợp lệ",
        "Invalid ink" => "Nét viết không hợp lệ",
        "Notes may contain embedded raster images only" => "Ghi chú chỉ có thể chứa ảnh được nhúng sẵn",
        "Unsupported note item" => "Ghi chú có nội dung không được hỗ trợ",
        "Invalid pixel eraser data" => "Dữ liệu vùng tẩy không hợp lệ",
        "Invalid note" => "Ghi chú không hợp lệ",
        "no pages" => "không có trang nào",
        "The Word file of a note is missing" => "Thiếu tệp Word của một ghi chú",
        "The PDF behind a page is missing" => "Thiếu tệp PDF gốc của một trang",
        "Backup contains no notes" => "Bản sao lưu không có ghi chú nào",
        "DOCX exceeds the 25 MB import limit" => "Tệp Word lớn hơn 25 MB",
        "DOCX archive has too many entries" => "Tệp Word này quá phức tạp",
        "DOCX expands beyond the 100 MB import limit" => "Tệp Word này quá lớn",
        "This is not a Word document" => "Đây không phải là tài liệu Word",
        "Malformed DOCX XML" => "Tệp Word bị lỗi",
        "DOCX text exceeds import limit" => "Tệp Word có quá nhiều chữ",
        "DOCX exceeds the 2,000-page import limit" => "Tệp Word dài hơn 2.000 trang",
        "Unsupported embedded image" => "Ảnh nhúng không được hỗ trợ",
        "No pages to export" => "Không có trang nào để xuất",
        "FreeInk files must be smaller than 1 GB" => "Tệp FreeInk phải nhỏ hơn 1 GB",
        "File too large (75 MB limit)" => "Tệp quá lớn (tối đa 75 MB)",
        "Image exceeds the 100-megapixel import limit" => "Ảnh vượt quá giới hạn 100 megapixel",
        "Invalid image data" => "Dữ liệu ảnh không hợp lệ",
        "Could not determine local app data directory" => "Không tìm thấy thư mục dữ liệu ứng dụng",
        "Note is missing an id" => "Ghi chú thiếu mã định danh",
        "PDF exceeds the 300 MB limit" => "PDF vượt quá giới hạn 300 MB",
        "This PDF cannot be exported" => "Không thể xuất PDF này",
        "This PDF has fewer pages than the note" => "PDF này có ít trang hơn ghi chú",
        "Network error" => "Lỗi mạng",
        "Invalid release metadata" => "Không đọc được thông tin bản cập nhật",
        "Download failed" => "Tải xuống thất bại",
        "Downloaded file is empty" => "Tệp tải về bị trống",
        "Downloaded archive is corrupted" => "Tệp tải về bị hỏng",
        "Downloaded file is not a valid Windows executable" => "Tệp tải về không phải là ứng dụng Windows hợp lệ",
        "{count} notes moved from the old FreeInk" => "Đã chuyển {count} ghi chú từ FreeInk cũ",
        "{count} notes copied from the other FreeInk on this computer. What you write from now on is only here." => {
            "Đã chép {count} ghi chú từ bản FreeInk kia trên máy này. Từ giờ, những gì bạn viết chỉ có ở đây."
        }
        "The other FreeInk on this computer is open. Close it, then press OK to copy your notes to this one." => {
            "Bản FreeInk kia trên máy này đang mở. Hãy đóng nó, rồi bấm OK để chép ghi chú sang đây."
        }
        "The notes of the other FreeInk on this computer could not be copied. They are still there. Start without them?" => {
            "Không chép được ghi chú của bản FreeInk kia trên máy này. Chúng vẫn còn nguyên ở đó. Mở FreeInk mà không có chúng?"
        }
        "FreeInk {version} is ready. Windows asks for an administrator to install it." => {
            "FreeInk {version} đã sẵn sàng. Windows sẽ hỏi quyền quản trị viên để cài."
        }
        "Nothing was installed. An administrator has to agree" => {
            "Chưa cài gì cả. Cần quản trị viên đồng ý"
        }
        "FreeInk {version} is ready. It installs when you close the app." => {
            "FreeInk {version} đã sẵn sàng. Bản mới sẽ được cài khi bạn đóng ứng dụng."
        }
        "Your latest changes could not be saved. Close anyway and lose them?" => {
            "Không thể lưu các thay đổi mới nhất. Vẫn đóng và mất chúng?"
        }
        "The download is incomplete" => "Tệp tải về chưa đầy đủ",
        "Cannot read the download" => "Không đọc được tệp tải về",
        "The release has no checksum, so nothing was installed" => {
            "Bản phát hành thiếu mã kiểm tra nên chưa được cài"
        }
        "The download does not match the release" => "Tệp tải về không khớp với bản phát hành",
        "Update failed" => "Cập nhật thất bại",
        "\"{title}\" was deleted on another device." => "\"{title}\" đã bị xóa trên thiết bị khác.",
        "Two devices changed the same place in \"{title}\". What you wrote is still there, but please check how it looks." => "Hai thiết bị sửa cùng một chỗ trong \"{title}\". Những gì bạn viết vẫn còn, nhưng hãy xem lại trang đó.",
        "{count} notes need a newer FreeInk. Update it to see their changes." => "{count} ghi chú cần bản FreeInk mới hơn. Hãy cập nhật để thấy thay đổi của chúng.",
        "{count} notes are damaged in the cloud. Here they stay as they are." => "{count} ghi chú bị hỏng trên đám mây. Trên máy này chúng vẫn nguyên vẹn.",
        "Sign in to FreeInk Cloud again. Your notes are safe on this computer." => "Hãy đăng nhập lại FreeInk Cloud. Ghi chú của bạn vẫn an toàn trên máy này.",
        "The server cannot be reached. Check the address and the internet connection." => "Không kết nối được với máy chủ. Hãy kiểm tra địa chỉ và mạng.",
        "Your space in the cloud is full. New changes stay on this computer." => "Chỗ của bạn trên đám mây đã đầy. Thay đổi mới chỉ nằm trên máy này.",
        "This FreeInk and the server do not fit together. Update both." => "Bản FreeInk này không hợp với máy chủ. Hãy cập nhật cả hai.",
        "This is not the address of a server" => "Đây không phải địa chỉ của một máy chủ",
        "The user name or the password is wrong" => "Sai tên người dùng hoặc mật khẩu",
        "The password or the code is wrong" => "Sai mật khẩu hoặc mã",
        "This user name is taken" => "Tên người dùng này đã có người dùng",
        "This server takes no new accounts" => "Máy chủ này không nhận tài khoản mới",
        "This server needs an invitation, and this one is not valid" => "Máy chủ này cần lời mời, và lời mời này không dùng được",
        "A user name has 3 to 64 letters without accents, digits or . _ - @ +" => "Tên người dùng có 3 đến 64 ký tự: chữ không dấu, số hoặc . _ - @ +",
        "Too many requests. Try again in a minute" => "Bạn thử quá nhiều lần. Hãy thử lại sau một phút",
        "There is no such device" => "Không có thiết bị này",
        "Sign in again" => "Hãy đăng nhập lại",
        "I have written it down" => "Tôi đã ghi lại",
        "Sign in" => "Đăng nhập",
        "Create account" => "Tạo tài khoản",
        "Write down your recovery code" => "Hãy ghi lại mã khôi phục",
        "If you forget your password, only this code opens your notes in the cloud again. Nobody can send you a new one. Keep it on paper or in a password manager." => "Nếu quên mật khẩu, chỉ mã này mở lại được ghi chú trên đám mây. Không ai gửi lại mã khác được. Hãy ghi ra giấy hoặc cất trong trình quản lý mật khẩu.",
        "Have the same notes on all your computers. FreeInk encrypts them before they leave this one, so nobody else can read them." => "Có cùng ghi chú trên mọi máy tính của bạn. FreeInk mã hóa chúng trước khi gửi đi, nên không ai khác đọc được.",
        "The notes go through a server that you or somebody you know runs. FreeInk has none of its own." => "Ghi chú đi qua một máy chủ do bạn hoặc người quen vận hành. FreeInk không có máy chủ riêng.",
        "How this works" => "Cách hoạt động",
        "New account" => "Tài khoản mới",
        "Address of the server" => "Địa chỉ máy chủ",
        "User name" => "Tên người dùng",
        "New password, at least 10 letters" => "Mật khẩu mới, ít nhất 10 ký tự",
        "Invitation, if you have one" => "Lời mời, nếu có",
        "Recovery code" => "Mã khôi phục",
        "I forgot my password" => "Tôi quên mật khẩu",
        "All notes of this computer go to the cloud, and those of your other devices come here." => "Mọi ghi chú trên máy này sẽ lên đám mây, và ghi chú từ các thiết bị khác của bạn sẽ về đây.",
        "Your notes are on their way…" => "Đang gửi và nhận ghi chú…",
        "No connection. FreeInk tries again by itself." => "Không có kết nối. FreeInk sẽ tự thử lại.",
        "The last changes go to the cloud soon." => "Các thay đổi mới nhất sắp được gửi lên đám mây.",
        "All notes are in the cloud." => "Mọi ghi chú đã có trên đám mây.",
        "Check now" => "Kiểm tra ngay",
        "Space" => "Dung lượng",
        "{used} MB of {all} MB" => "{used} MB trên {all} MB",
        "Devices" => "Thiết bị",
        "This computer" => "Máy này",
        "used today" => "dùng hôm nay",
        "used {days} days ago" => "dùng {days} ngày trước",
        "Sign out" => "Đăng xuất",
        "Stop using it on this computer" => "Ngừng dùng trên máy này",
        "Your notes stay here and in the cloud." => "Ghi chú của bạn vẫn còn ở đây và trên đám mây.",
        "Saved on this device and in the cloud" => "Đã lưu trên thiết bị này và trên đám mây",
        other => other,
    };
    mapped.to_string()
}

pub fn tr_fmt(lang: Language, key: &str, vars: &[(&str, &str)]) -> String {
    let mut out = tr(lang, key);
    for (k, v) in vars {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

/// Translate a message or error whose parts are joined like "Save failed: Invalid file: …".
/// Parts from the system stay as they are.
pub fn tr_message(lang: Language, text: &str) -> String {
    let whole = tr(lang, text);
    if whole != text {
        return whole;
    }
    if let Some(total) = text.strip_prefix("Page numbers must be between 1 and ") {
        let key = "Page numbers must be between 1 and {total}";
        return tr_fmt(lang, key, &[("total", total)]);
    }
    match text.split_once(": ") {
        Some((head, rest)) => format!("{}: {}", tr(lang, head), tr_message(lang, rest)),
        None => whole,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_en_and_vi() {
        assert_eq!(tr(Language::En, "My notes"), "My notes");
        assert_eq!(tr(Language::Vi, "My notes"), "Ghi chú của tôi");
        assert_eq!(tr(Language::Vi, "Export PDF"), "Xuất PDF");
        assert_eq!(
            tr_fmt(Language::Vi, "Saved · {file}", &[("file", "abc.freeink")]),
            "Saved · abc.freeink"
        );
        let error = "Save failed: Invalid file: disk 7";
        assert_eq!(tr_message(Language::En, error), error);
        assert_eq!(
            tr_message(Language::Vi, error),
            "Lưu thất bại: Tệp không hợp lệ: disk 7"
        );
        assert_eq!(
            tr_message(Language::Vi, "Page numbers must be between 1 and 6"),
            "Số trang phải từ 1 đến 6"
        );
    }
}
