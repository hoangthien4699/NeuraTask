# Rà soát đặc tả TaskBotTHS

Đối chiếu với gemini-code-1797308035960.md, mục 1–4. Đây là đánh giá thiết kế trước triển khai. Chưa có mã nguồn, Cargo.toml hay bản chạy để kiểm chứng.

## Mục tiêu và điểm mạnh cần giữ

Ứng dụng giúp người dùng xử lý task ClickUp được giao trên máy cá nhân. Người dùng quyết định lúc bắt đầu sửa mã và lúc hoàn tất. Hai màn hình Task và Link Dự án đã đủ cho phạm vi này.

- Liên kết thủ công giúp người dùng kiểm soát kho mã mà agent được truy cập. Sau khi lưu, task chờ liên kết tự đi vào phân tích.
- Phân tích chỉ đọc và báo cáo phạm vi tác động giúp người dùng quyết định trước khi sửa. So sánh mô tả giúp tránh gọi lại AI chỉ vì đổi hạn hoặc có bình luận mới.
- Tách câu hỏi kỹ thuật khỏi câu hỏi nghiệp vụ giúp chuyển đúng người xử lý. Ngữ cảnh từng dự án giúp xác định vai trò cần kiểm thử.
- Yêu cầu đính kèm APK trước khi đóng task Android giúp tester nhận được bản cần kiểm tra.

## Những điểm cần sửa trước khi triển khai

| Mục | Rủi ro | Cách xử lý đề xuất |
|---|---|---|
| 2.5, 4.2 | Sơ đồ dẫn cả task sẵn sàng về đánh giá lại. Tùy chọn chuyển thẳng sang sẵn sàng có thể bỏ qua thông tin còn thiếu. | Cho task sẵn sàng chờ Thực thi. Chọn phương án Lưu & Đánh giá lại đã có ở mục 2.5. Nếu vẫn thiếu, quay lại chờ. |
| 2.7–2.8, 4.2 | Sơ đồ nối cả xác nhận hoàn tất vào Tiếp tục CLI Agent và từ đó đi thẳng tới tính ước lượng. | Sau khi gỡ vướng, trở lại thực thi. Chỉ cho hoàn tất sau khi có kết quả test, review và người dùng xác nhận. |
| 2.1, 2.3 | Một task có thể khớp nhiều liên kết khác repo. | Hiện nguồn ID và đường dẫn tương ứng. Khi mâu thuẫn, chặn agent và yêu cầu chọn liên kết. Gắn phiên đang chạy với cấu hình lúc bắt đầu. |
| 2.2, 2.4 | Mật khẩu trong Markdown có thể đi vào Git, đầu vào AI và nhật ký. Chỉ nhắc agent “đọc” chưa bảo đảm chỉ đọc. | Đề xuất thay mật khẩu trong Markdown bằng tham chiếu tới kho bí mật hệ điều hành. Chỉ cấp cho bước test cần dùng. Giới hạn quyền ghi thực tế của tiến trình phân tích, chặn chạy nếu không bảo đảm được. |
| 2.5, 2.6 | Mô tả có thể thay đổi khi người dùng đang nhập hoặc sau lần phân tích. | Tách bản gốc và bổ sung cục bộ. Kiểm tra phiên bản trước khi ghi hoặc thực thi. Nếu thay đổi, giữ bản nháp, hiển thị khác biệt và đánh giá lại. Tránh quét hai lần khi nhận lại chính phần vừa đồng bộ. |
| 2.7 | Bình luận mới nhất có thể không trả lời câu hỏi. | Lưu ID câu hỏi, người dự kiến trả lời và mốc bình luận. Bỏ qua bot và phản hồi đã xử lý. Chỉ tự tiếp tục khi xác định đúng câu hỏi và người trả lời. Nếu mơ hồ, cho người dùng chọn phản hồi. |
| 2.6, 2.8 | Bấm đúp, mất mạng hoặc khởi động lại có thể tạo hai phiên, đổi hạn hoặc tải trùng APK. | Lưu mốc bấm, hạn đã chốt và kết quả từng bước. Khóa thao tác trùng. Khi chưa rõ kết quả ghi, đối chiếu ClickUp trước khi thử lại. Chỉ chọn APK đúng biến thể từ lần build hiện tại trong vùng làm việc của task. |

### Luồng thay thế cho mục 4.2

1. Kéo task được giao → kiểm tra liên kết → nếu thiếu thì chờ liên kết → phân tích chỉ đọc.
2. Thiếu thông tin → chờ bổ sung hoặc thay đổi mô tả → phân tích lại. Vẫn cho phép người dùng chủ động quét lại theo mục 3.2.
3. Đủ thông tin → chờ **Thực thi** → ghi nhận thời điểm bấm và chốt hạn → chuẩn bị vùng làm việc riêng, đồng bộ trạng thái đang làm và hạn → chạy agent. Nếu bước chuẩn bị hoặc đồng bộ lỗi, dừng trước khi sửa mã.
4. Gặp vướng mắc → chờ chỉ thị kỹ thuật hoặc phản hồi nghiệp vụ phù hợp → quay lại bước đang làm. Sau sửa mã, kiểm thử theo vai trò và review. Nếu sửa tiếp, chạy lại các kiểm tra bị ảnh hưởng.
5. Chờ người dùng xem kết quả → bấm **Hoàn tất** → tính ước lượng nội bộ → riêng Android phải build và tải APK thành công → ghi hạn đã chốt, ước lượng và trạng thái hoàn tất lên ClickUp → xác nhận thành công rồi mới hiện Đã xong.
6. Lỗi ở bước nào thì hiển thị bước đó, kết quả đã lưu và hành động khôi phục. Không tự khởi chạy lại toàn bộ quy trình.

## UI đề xuất theo mục 3

**Thanh trên cùng** giữ hai mục điều hướng, thêm lần đồng bộ thành công gần nhất và nút Đồng bộ lại. Khi mất mạng, báo dữ liệu đang hiển thị có thể đã cũ.

**Danh sách Task** giữ hai cột. Bên trái có tìm theo mã, tên hoặc dự án, bộ lọc trạng thái kèm số lượng và lối tắt Cần tôi xử lý. Phân biệt Đang phân tích với Đang thực thi. Giữ lựa chọn, bộ lọc, vị trí cuộn và bản nháp riêng từng task khi đồng bộ hoặc chuyển màn hình.

**Chi tiết Task** đặt mã, tiêu đề, trạng thái bot, trạng thái ClickUp và hạn ở đầu. Ghi rõ hạn dự kiến hoặc đã chốt, kèm múi giờ. Đặt hành động chính ở vị trí cố định. Thu gọn nhật ký và đường dẫn dài, cho phép xem đầy đủ và sao chép. Dùng nhãn chữ cùng màu trạng thái, hỗ trợ bàn phím và chuyển sang danh sách → chi tiết khi cửa sổ hẹp.

| Tình huống | Thông tin cần thấy ngay | Hành động chính |
|---|---|---|
| Chưa liên kết | Tên dự án và loại ID | Link Dự án, điền sẵn dự án và quay lại task sau khi lưu |
| Cần bổ sung | Câu hỏi còn thiếu, ô nhập và phạm vi chia sẻ mặc định Chỉ trên máy | Lưu & Đánh giá lại. Nếu chọn ClickUp, xem trước phần nối thêm |
| Sẵn sàng | Tóm tắt tác động, repo, nhánh gốc, hạn và trạng thái sẽ ghi lên ClickUp | Thực thi |
| Đang chạy hoặc build | Bước hiện tại, tiến độ thực và log đã lọc | Xem nhật ký |
| Chờ kỹ thuật | Lỗi, bước bị dừng và ô chỉ thị | Gửi lệnh & Tiếp tục |
| Chờ tester | Câu hỏi, người nhận, thời điểm gửi và phản hồi | Xem trao đổi trên ClickUp |
| Chờ kiểm tra | Diff, kết quả theo vai trò, mục chưa chạy, kết quả review | Hoàn tất hoặc Hoàn tất & gửi APK với Android |
| Lỗi | Lỗi ở bước nào, bước nào đã thành công | Thử lại bước lỗi khi an toàn |

**Link Dự án** hiển thị cả dự án chưa liên kết như mục 2.1. Cho tìm kiếm, lọc, sửa và gỡ. Dùng một bộ chọn loại dự án thay cho checkbox Android trùng thông tin. Chỉ mở lệnh build và mẫu đường dẫn APK khi chọn Android. Kiểm tra repo, nhánh, tệp Markdown, CLI và trạng thái ClickUp ngay tại trường nhập. Đưa cấu hình ít dùng vào phần nâng cao. Không hiển thị công thức ước lượng.

## Công nghệ và thư viện

| Phân loại | Kết luận |
|---|---|
| Yêu cầu mục 1 và 3 | Ứng dụng desktop Rust chạy trên macOS và Windows, mở bằng cửa sổ ứng dụng, lưu cấu hình và trạng thái cục bộ. Không yêu cầu người dùng mở trình duyệt. |
| Lựa chọn trong tài liệu | Mục 3 gợi ý iced hoặc Tauri v2 với Rust backend. Đề xuất iced nếu ưu tiên viết cả UI bằng Rust. Tauri v2 vẫn phù hợp nếu chấp nhận giao diện WebView trong cửa sổ ứng dụng. |
| Tích hợp | ClickUp, Git, CLI Agent cấu hình theo dự án, tệp Markdown và quy trình build riêng cho Android. Claude và lệnh Gradle trong tài liệu chỉ là ví dụ. |
| Chưa quy định | Phiên bản iced, thư viện HTTP, cơ sở dữ liệu, runtime bất đồng bộ và thư viện quản lý bí mật. Chưa có căn cứ bắt buộc thêm thư viện cụ thể. |

## Kiểm tra nghiệm thu trên cả macOS và Windows

- [ ] Mở app độc lập, chuyển màn hình bằng bàn phím, thu hẹp cửa sổ và dùng đường dẫn có dấu, khoảng trắng. Nút chính vẫn truy cập được.
- [ ] Repo chưa liên kết hoặc khớp mâu thuẫn không chạy agent. Lưu liên kết hợp lệ chỉ kích hoạt một lần phân tích.
- [ ] Trước Thực thi, thử ghi tệp và đổi nhánh từ tiến trình phân tích đều bị chặn. Không đổi trạng thái ClickUp. Chỉ ghi mô tả khi người dùng chọn đồng bộ.
- [ ] Khi thiếu thông tin, đổi hạn hoặc thêm bình luận không gọi AI. Sửa mô tả hoặc lưu bổ sung kích hoạt đúng một lần đánh giá cho cùng nội dung mới.
- [ ] Bấm Thực thi hai lần liên tiếp chỉ tạo một phiên và một hạn. Đóng mở app không làm đổi hạn.
- [ ] Bình luận của bot, sai người hoặc sai chủ đề không tự mở khóa. Phản hồi đúng chỉ được xử lý một lần.
- [ ] Không hiển thị test chưa chạy là đã đạt. Không tự đóng task sau khi agent báo xong.
- [ ] Android build lỗi, chỉ có APK cũ hoặc tải lên lỗi đều không đóng task. Nếu tải thành công nhưng đổi trạng thái lỗi, thử lại không tải trùng. Dự án khác bỏ qua APK.
- [ ] Đối chiếu Cargo.toml, Cargo.lock, mã tích hợp và bản chạy trên hai hệ điều hành trước khi xác nhận tuân thủ.
