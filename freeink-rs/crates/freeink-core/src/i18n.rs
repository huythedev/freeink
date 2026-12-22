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
        "YOUR WORKSPACE" => "KHÔNG GIAN CỦA BẠN",
        "ALL NOTES" => "TẤT CẢ GHI CHÚ",
        "New note" => "Ghi chú mới",
        "Search notes…" => "Tìm ghi chú…",
        "No matching notes" => "Không có ghi chú phù hợp",
        "Saved locally on this device" => "Được lưu trên thiết bị này",
        "Free forever · No account needed" => "Miễn phí mãi mãi · Không cần tài khoản",
        "Untitled note" => "Ghi chú chưa đặt tên",
        "Unsaved" => "Chưa lưu",
        "Delete this note permanently?" => "Xóa vĩnh viễn ghi chú này?",
        "page" | "pages" => "trang",
        "Page" => "Trang",
        "Previous page" => "Trang trước",
        "Next page" => "Trang sau",
        "Items" => "Đối tượng",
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
        "Unlink file" => "Hủy liên kết tệp",
        "Open .freeink file…" => "Mở tệp .freeink…",
        "Back up all notes…" => "Sao lưu tất cả ghi chú…",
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
        "Paper" => "Giấy",
        "Width" => "Độ dày",
        "Ink smoothing" => "Làm mượt nét",
        "Natural" => "Tự nhiên",
        "To front" => "Lên trên cùng",
        "To back" => "Xuống dưới cùng",
        "Image inserted" => "Đã chèn ảnh",
        "There is no picture to paste" => "Không có ảnh để dán",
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
        "White" => "Nền trắng",
        "Transparent" => "Trong suốt",
        "Current note (.freeink)" => "Ghi chú hiện tại (.freeink)",
        "All notes backup" => "Sao lưu tất cả ghi chú",
        "Pen / Pencil / Highlighter" => "Bút mực / Bút chì / Bút đánh dấu",
        "Eraser / Pixel eraser" => "Tẩy / Tẩy từng phần",
        "Lasso / Shapes / Text / Pan" => "Khoanh chọn / Hình dạng / Văn bản / Di chuyển",
        "Pan canvas" => "Di chuyển trang",
        "Save / sync linked .freeink" => "Lưu / đồng bộ tệp .freeink",
        "Save as .freeink" => "Lưu thành tệp .freeink",
        "Open .freeink / PDF / DOCX / Image" => "Mở tệp .freeink / PDF / DOCX / Ảnh",
        "PDF opened, the original file stays as it is" => "Đã mở PDF, tệp gốc được giữ nguyên",
        "This PDF is protected with a password" => "PDF này được bảo vệ bằng mật khẩu",
        "This PDF is damaged or not supported" => "PDF này bị hỏng hoặc không được hỗ trợ",
        "This PDF is damaged. Print it to a new PDF and open that one." => "PDF này bị hỏng. Hãy in nó ra một PDF mới rồi mở tệp mới đó.",
        "This PDF has no pages" => "PDF này không có trang nào",
        "Export dialog" => "Xuất ghi chú",
        "Undo / Redo" => "Hoàn tác / Làm lại",
        "Delete selection" => "Xóa phần đã chọn",
        "Image (PNG/JPG)" => "Ảnh (PNG/JPG)",
        "Keyboard shortcuts" => "Phím tắt",
        "Performance HUD" => "Hiển thị hiệu năng",
        "Custom color" => "Màu tùy chỉnh",
        "Hex color" => "Mã màu hex",
        "Hue" => "Sắc màu",
        "Saturation" => "Độ bão hòa",
        "Brightness" => "Độ sáng",
        "Page copied to clipboard" => "Đã sao chép ảnh trang vào bộ nhớ tạm",
        "Note deleted" => "Đã xóa ghi chú",
        "New note created" => "Đã tạo ghi chú mới",
        "Note duplicated" => "Đã nhân bản ghi chú",
        "Page added" => "Đã thêm trang",
        "Editable note imported" => "Đã nhập ghi chú có thể chỉnh sửa",
        "File unlinked · note remains saved in FreeInk" => {
            "Đã hủy liên kết · ghi chú vẫn lưu trong FreeInk"
        }
        "Undo" => "Hoàn tác",
        "Redo" => "Làm lại",
        "Fit" => "Vừa trang",
        "Options" => "Tùy chọn",
        "Line" => "Đường thẳng",
        "Arrow" => "Mũi tên",
        "Rectangle" => "Hình chữ nhật",
        "Ellipse" => "Hình elip",
        "Triangle" => "Hình tam giác",
        "Type your note…" => "Nhập nội dung…",
        "Keeps every stroke, shape, text box, image, and eraser mask fully editable." => {
            "Giữ nguyên toàn bộ nét viết, hình vẽ, chữ, ảnh và vùng tẩy để mở sửa lại sau."
        }
        "Updates" => "Cập nhật",
        "Checking…" => "Đang kiểm tra…",
        "Download update" => "Tải cập nhật",
        "Downloading…" => "Đang tải…",
        "Restart to update" => "Khởi động lại để cập nhật",
        "You have the latest FreeInk version." => "Bạn đang dùng phiên bản FreeInk mới nhất.",
        "Update ready to install" => "Bản cập nhật đã sẵn sàng cài đặt",
        "Could not open your saved notes. Changes are not being saved; use Save to .freeink file to keep them." => {
            "Không thể mở ghi chú đã lưu. Thay đổi chưa được lưu; hãy dùng Lưu thành tệp .freeink để giữ lại."
        }
        "{count} damaged notes could not be opened. They were left untouched in the database." => {
            "Không thể mở {count} ghi chú bị hỏng. Chúng vẫn được giữ nguyên trong cơ sở dữ liệu."
        }
        "Could not save notes before updating" => "Không thể lưu ghi chú trước khi cập nhật",
        "Update failed" => "Cập nhật thất bại",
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
    }
}
