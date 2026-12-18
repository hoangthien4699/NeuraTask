# NeuraTask 0.13.0

Ứng dụng Rust và iced chạy trên máy cá nhân. Bản macOS Apple Silicon đóng gói tại NeuraTask.app, ký cục bộ. Nếu đang mở bản cũ, thoát bằng Cmd+Q trước khi mở lại. Chỉ một tiến trình được giữ SQLite. Không hạ phiên bản sau khi đã lưu dữ liệu mới.

## Pet nổi

Bấm **Pet** để thu gọn cửa sổ chính. Trên Windows và macOS, giữ và kéo thân pet để di chuyển. Pet nhớ vị trí sau khi thả. Trên Windows, Pet giữ nhịp hoạt ảnh mục tiêu 60 khung hình/giây kể cả khi bạn không di chuột. Trên macOS, Pet giảm tốc độ sau 4 giây không tương tác. Bấm pet để trở lại màn hình trước đó hoặc bấm bong bóng để mở task vừa thay đổi. Bong bóng tự ẩn sau khoảng 6 giây. Bạn cũng có thể bấm **×** để ẩn ngay. Bấm số cạnh pet để mở hộp thông báo và xem các mục chưa đọc.

NeuraTask kiểm tra nhanh thay đổi trên ClickUp khoảng 15 giây một lần khi ứng dụng đang mở, kể cả khi Agent đang làm việc. Bản đồng bộ gần nhất làm mốc để tránh báo lặp. Dữ liệu chi tiết được đồng bộ khi tiến trình xử lý rảnh. Mỗi cập nhật được phát hiện là một mục chưa đọc riêng, kể cả các cập nhật liên tiếp của cùng một task. Ẩn bong bóng vẫn giữ mục đó trong hộp thông báo. Khi thu gọn, pet phát một tiếng báo cho mỗi lượt có cập nhật và hiển thị task mới hoặc trạng thái mới. Bấm thông báo để mở task.

Khi cửa sổ chính mở, NeuraTask gửi banner qua macOS. Chọn **Cho phép** khi macOS hỏi, hoặc bật NeuraTask trong **Cài đặt hệ thống → Thông báo**. Khi có nhiều thông báo cùng lượt, bấm banner tổng hợp để mở hộp thông báo.

![Pet báo task đổi trạng thái](docs/pet.png)

## Giao diện

Chọn **Tất cả dự án** trong thanh bên để lọc theo một dự án. Ký hiệu viết tắt và màu dự án xuất hiện cả trong danh sách và trên task. Bấm tên nhóm để thu gọn hoặc mở rộng. Trong **Tổng quan**, NeuraTask gợi ý bước tiếp theo dựa trên trạng thái hiện tại. Chọn **Phân tích với CLI** để mở terminal sau khi phân tích.

Bản macOS 0.13.0 được đóng gói ở chế độ release, ưu tiên GPU qua wgpu và có bộ dựng dự phòng tiny-skia. Khi cửa sổ chính mất tiêu điểm, bot dừng chuyển động nhưng vẫn nhận kết quả từ tiến trình nền. Dùng Tab và Shift+Tab để chuyển ô. Từ màn hình chào, chọn Kết nối ClickUp, nhập token cá nhân và nhấn Enter. Nếu có nhiều Workspace, chọn một tên trong danh sách rồi nhấn Kết nối.

Chạy `cargo run --release --features gpu -- --ui-benchmark` để đo số lần dựng biểu tượng trong 9 giây trên cửa sổ riêng không truy cập SQLite hay ClickUp. Phép đo này không đếm số khung được màn hình vật lý hiển thị.

Trên Windows, `run-windows.ps1` bật tăng tốc đồ họa và giữ bộ vẽ phần mềm dự phòng. Dùng `NeuraTask.exe --ui-benchmark-scroll` để cuộn danh sách 240 task mẫu trong 30 giây và kiểm tra tải giao diện.


Mèo máy THS chớp mắt, vẫy tay, nhìn theo con trỏ trong cửa sổ và từ từ nhìn về giữa khi con trỏ rời cửa sổ. Bấm vào mèo để thấy mèo cười khi bật chuyển động. Xanh dương báo sẵn sàng, xanh lá báo hoàn tất, vàng báo cần thao tác, tím báo chờ phản hồi hoặc kiểm tra. Nút **Tắt chuyển động** trên thanh trên cùng dừng hoạt ảnh và ghi nhớ lựa chọn khi mở lại ứng dụng.

Bản vá cục bộ trong vendor/iced_tiny_skia áp dụng cùng một phép biến đổi cho vùng cắt và đường vẽ Canvas trên màn hình 1× và Retina. Tệp docs/NeuraTask.gif được xuất từ mã vẽ của ứng dụng bằng cargo test export_bot -- --ignored.

## Chi tiết task

Danh sách bên trái nhóm theo dự án ClickUp. Bấm tên dự án để thu gọn. Tìm kiếm mở các nhóm có kết quả. **Ưu tiên** đưa task đang chạy, lỗi và việc cần phản hồi lên đầu, sau đó xét hạn và ID. Có thể đổi sang **Hạn gần**, **Tên A–Z** hoặc **ID**.


Chọn task để mở **Tổng quan**. Tiêu đề, trạng thái và các tab luôn nằm ở đầu khung khi cuộn. Các nút thực thi và duyệt nằm dưới cùng.

| Tab | Nội dung |
| --- | --- |
| Tổng quan | Yêu cầu rút gọn, câu hỏi cho tester, tiến trình hoặc kết quả và bước tiếp theo |
| Phân tích | Báo cáo Markdown và nút cập nhật từ chat |
| Ghi chú | Nội dung riêng cho Agent. Dấu * báo bản nháp chưa lưu, dấu • báo đã có ghi chú |
| ClickUp | Ngày tạo, mô tả đầy đủ, trạng thái, bình luận, tệp và người theo dõi |
| Nhật ký | Hoạt động Claude, kết quả đầy đủ, đường dẫn mã nguồn, nhánh gốc, nhánh task và lịch sử xử lý |

![Tổng quan task](docs/analysis-chat.png)

## Terminal Windows

Cần WebView2 Runtime, Rust và bộ công cụ C tương ứng. Chạy từ PowerShell trong thư mục dự án.

- `./run-windows.ps1` build và mở NeuraTask. Với Rust GNU, script chép WebView2Loader.dll vào cạnh file exe.
- `./run-windows.ps1 -Grid` mở bốn phiên PowerShell độc lập ở thư mục dự án, không mở SQLite hay ClickUp.
- `./run-windows.ps1 -Check` kiểm tra dữ liệu hai chiều qua bốn phiên ConPTY và xterm.js bằng chương trình phản hồi cục bộ.

Trong NeuraTask, mở **PowerShell** từ màn hình chào hoặc **Terminal** để chọn thư mục cho Claude Code. NeuraTask tìm claude.exe trong ~/.local/bin và PATH hoặc dùng đường dẫn của dự án. **+ PS** mở thêm PowerShell. Chọn số để phóng to một phiên, **Lưới** để xem tất cả, **Công việc** để giữ phiên chạy nền. Chế độ độc lập chỉ có PowerShell. Thoát cửa sổ sẽ dừng các phiên.

Kéo chọn rồi nhấn Ctrl+C để sao chép. Ctrl+C khi không chọn sẽ gửi tín hiệu ngắt. Ctrl+V dán, Ctrl+Plus và Ctrl+Minus đổi cỡ chữ, Ctrl+0 đặt lại. Mỗi ô giữ tối đa 10.000 dòng cuộn. xterm.js 5.5.0 và FitAddon 0.10.0 được đóng gói cục bộ trong vendor cùng giấy phép.

## Terminal macOS

Mỗi cửa sổ NeuraTask hỗ trợ tối đa 4 phiên Claude CLI tương tác. Từ terminal, bấm **+ Task** để trở về danh sách, chọn task khác rồi mở terminal của task đó. **+ CLI** mở một phiên riêng trong thư mục bạn chọn. Bấm **Terminal · N** trên thanh chính để xem lại các phiên.

**Lưới** tự chia màn hình theo số phiên. Bấm vào ô để nhập, viền xanh cho biết ô đang nhận bàn phím. Chọn số ô để phóng to. Muốn dừng riêng một phiên, chọn số ô rồi bấm **Dừng phiên**. Bấm **Công việc** để giữ các phiên chạy nền. Thoát ứng dụng sẽ đóng các terminal.

Các phiên tương tác chạy song song. NeuraTask vẫn xử lý lần lượt các lệnh tự động như phân tích, kiểm thử và build. Dừng phiên của task trước khi chạy lại tác vụ tự động trên chính task đó.

Chọn **Terminal** trên thanh chính rồi chọn thư mục để mở một phiên Claude Code độc lập. Claude làm việc trực tiếp trong thư mục bạn chọn. Phiên riêng không tự cập nhật task hoặc ClickUp. Để tiếp tục phiên của một task, chọn **Mở terminal** trong chi tiết task.

NeuraTask nhúng SwiftTerm 1.99.6 trực tiếp vào cửa sổ AppKit. Claude CLI chạy trong PTY. SwiftTerm xử lý bàn phím, chọn văn bản, cuộn và thay đổi kích thước. Kéo chọn rồi nhấn ⌘C để sao chép, ⌘V để dán, ⌘+ và ⌘− để chỉnh cỡ chữ. Lượt phân tích và thực thi tự động vẫn hiển thị nhật ký sự kiện cho đến khi chuyển sang phiên tương tác.

Bản macOS cần macOS 14 trở lên. Khi biên dịch cần Swift 6.2 và Xcode Command Line Tools. Mã nguồn SwiftTerm, phiên bản và giấy phép được đặt trong `vendor/SwiftTerm`. Kiểm tra nhập xuất native bằng `cargo run --features gpu -- --check-embedded-terminal` và kiểm tra màn hình mở Claude bằng `cargo run --features gpu -- --check-embedded-claude`.

## Terminal khi phân tích

Trong Tổng quan, chọn **Phân tích với CLI** để tạo phiên cho task mới hoặc báo cáo cũ. Thao tác này dùng Claude CLI cho lần phân tích đó, kể cả khi dự án mặc định quét cục bộ. Trong lúc chạy, **Xem trực tiếp** hiển thị đầu ra CLI. Chọn **Chat khi xong** để mở terminal khi Claude trả kết quả. Với phiên đã lưu, chọn **Mở terminal** để chat và **Cập nhật từ chat** sau khi thoát để đưa nội dung mới vào báo cáo. Terminal phân tích tắt các công cụ sửa mã. Claude CLI có thể lưu ngữ cảnh, tệp và ghi chú trong lịch sử phiên trên máy.

**Phân tích và làm nếu rõ** dùng Claude cho task đã chọn rồi chuyển thẳng sang thực thi nếu mục tiêu đủ rõ và các kiểm tra khởi chạy đều đạt. Nếu còn quyết định nghiệp vụ quan trọng, Claude được yêu cầu chỉ hỏi một câu. Thiếu từ khóa khớp hoặc tên tệp không cản trở thực thi. **Phân tích lại** chỉ cập nhật báo cáo theo cấu hình dự án.



## Chat trực tiếp khi thực thi

Trong chi tiết task, chọn **Mở terminal** để tiếp tục phiên lập trình Claude Code trong chính thư mục Git của task. Trong lúc tự động thực thi, chọn **Mở sau lượt này** và giữ màn hình task đó mở. NeuraTask chờ lượt tự động kết thúc, gồm cả các bước kiểm tra đã cấu hình. **Hủy chờ** bỏ yêu cầu. Khi chưa có phiên lập trình, đang chờ tester hoặc đã chuyển sang build, gửi APK hay đóng task, terminal không khả dụng.

Gõ trực tiếp rồi nhấn Enter, dùng các phím mũi tên để chọn, Esc để hủy, ⌘V để dán và Ctrl+C để ngắt. Gõ `/exit` để thoát Claude hoặc chọn **Dừng phiên**. Terminal dùng quyền tương tác của Claude CLI. Kiểm tra yêu cầu cấp quyền trước khi xác nhận. Nội dung terminal hiển thị trực tiếp, có thể chứa dữ liệu riêng tư.

Mở terminal đưa task về bước thực thi và bỏ kết quả kiểm tra cũ ngay cả khi bạn chỉ chat. Khi quay lại, chọn **Tiếp tục và kiểm tra lại** để Agent kiểm tra thay đổi trước khi duyệt. Khi quay về danh sách, NeuraTask tiếp tục đồng bộ tự động. Lịch sử hội thoại do Claude CLI quản lý.



## Theo dõi phiên Claude

Chọn **Nhật ký** trong task đang chạy để xem **Claude · Trực tiếp**. Khung này hiển thị nội dung Claude CLI phát ra, thao tác đọc và sửa tệp, lệnh cùng kết quả. Dòng đỏ và xanh là trích đoạn thay đổi Agent yêu cầu, hãy xem trạng thái công cụ để biết thao tác thành công hay thất bại. Khi phân tích, nhật ký hiển thị các thao tác tìm kiếm và đọc tệp do Claude CLI báo về.

Chọn **Thu gọn** hoặc **Xem chi tiết** để đóng và mở lại. Mỗi task giữ tối đa 160 sự kiện gần nhất trong bộ nhớ đến khi thoát app. Nội dung dài được rút gọn. NeuraTask lọc một số mẫu thông tin nhạy cảm, nhưng mã và đầu ra lệnh vẫn có thể chứa dữ liệu riêng tư. Nhật ký này không được đăng lên ClickUp.

![Minh họa phiên lập trình](docs/session.png)

## Đọc báo cáo phân tích

Mục **Cho tester** trong **Tổng quan** hiển thị bản nháp ngắn với tối đa một câu hỏi nghiệp vụ cho báo cáo AI mới. **Sao chép** lấy tiêu đề task và nội dung bản nháp vào clipboard. Hãy đọc lại trước khi gửi. NeuraTask không tự đăng bản nháp này lên ClickUp.

Khi task ở trạng thái **Cần bổ sung** hoặc **Sẵn sàng**, chọn **Hỏi tester** cạnh **Sao chép**. Kiểm tra bản nháp và người nhận, nhập ID ClickUp của tester nếu chưa có, rồi chọn **Gửi cho tester**. Bot đăng câu hỏi dưới dạng bình luận giao cho tester, giữ nguyên mô tả task và không đính kèm ghi chú riêng. Khi đồng bộ được phản hồi, bạn có thể đọc và phân tích lại.

Để nhập ghi chú có dấu trên macOS, chọn bộ gõ tiếng Việt Telex hoặc VNI.

Tab **Phân tích** hiển thị Markdown gồm tiêu đề, danh sách, chữ nhấn mạnh và mã nội dòng.

Khi phân tích bằng Claude CLI, hai phần được tạo cùng lúc. Với báo cáo cũ, ứng dụng tìm câu hỏi trong các mục cần làm rõ hoặc dùng mẫu gợi ý nếu không tìm thấy. Không cần chạy lại để xem báo cáo cũ.

## Claude CLI

Đăng nhập Claude Code bằng `claude auth login` và chọn tài khoản Claude.ai. NeuraTask kiểm tra phiên qua `claude auth status --json` khi gọi Claude để phân tích, sửa mã và build APK. Không cần nhập API key Anthropic. NeuraTask bỏ biến môi trường API key cho tiến trình Claude do ứng dụng mở và dừng nếu CLI báo phương thức xác thực khác. CLI tùy chỉnh vẫn dùng giao thức JSON riêng. Token ClickUp chỉ dùng cho ClickUp.

## Agent theo giai đoạn

Vào **Agent** để chọn vai trò và model Claude cho phân tích, lập trình, Review, QA và build APK. **Dùng gợi ý** điền Opus, Sonnet, Opus, Sonnet, Haiku theo thứ tự trên. Chỉ **Lưu cấu hình** mới áp dụng cho các dự án. Các task đã bắt đầu giữ cấu hình tại thời điểm thực thi. Khi lập trình xong, task chờ bạn bấm **Chạy Review và QA**.

**Chọn .md** nhập nội dung hướng dẫn từ tệp tin cậy, tối đa 32 KB. Bản sao hướng dẫn được lưu cục bộ và gửi cho Claude khi chạy bước đó. Không đặt thông tin bí mật trong tệp. NeuraTask bỏ phần YAML đầu tệp để kiểm soát riêng model và công cụ. Chọn lại tệp nếu sửa nội dung. Khi phân tích, Claude chỉ có các công cụ tìm kiếm và đọc tệp. Các bước còn lại dùng Agent được định nghĩa bằng `--agents` và chọn bằng `--agent`.

Phân tích và lập trình lưu ID riêng cho từng task. Phân tích chuyển báo cáo cho lập trình. Review và QA chạy phiên riêng trên cùng worktree, nhận yêu cầu và kết quả các bước trước. Nếu đánh giá không đạt, task chờ chỉ thị. Nếu CLI lỗi, task dừng ở bước đó để thử lại. Phân tích AI và build APK phụ thuộc cấu hình dự án.

![Cấu hình Agent gợi ý](docs/agents.png)

## Kết nối và liên kết

1. Mở **Liên kết dự án**. Nhập token ClickUp cá nhân. Khi đã kết nối, chọn Đổi token để thay thế token nếu cần. NeuraTask tự lấy danh sách Workspace và tự chọn nếu chỉ có một. Khi cập nhật token, ứng dụng giữ nguyên Workspace đã liên kết. Token chỉ được lưu vào kho hệ điều hành khi đồng bộ thành công. Thử với workspace kiểm thử trước. Một hồ sơ ứng dụng hỗ trợ một tài khoản và workspace.
2. Chọn List từ các task đã đồng bộ, sau đó chọn thư mục gốc Git có ít nhất một commit. Các mục **Tổng quan**, **Build & Deploy**, **Môi trường**, **Review & QA** và **Tích hợp** nằm trên đầu trang của dự án. Bot tự tìm Claude ở các vị trí cài đặt thông dụng. Nếu cần, chọn CLI tin cậy trước khi thực thi.
3. Bot đọc lại nhánh Git khi bắt đầu task và tạo worktree từ commit của nhánh đó. Agent tự đọc tài liệu và mã trong worktree. Thay đổi chưa commit ở thư mục gốc không đi theo worktree.
4. **Lưu liên kết** kích hoạt phân tích các task phù hợp đang chờ. Chọn **Danh sách Task** để xem báo cáo hoặc lọc **Cần tôi xử lý**. Đồng bộ chi tiết khoảng 2 phút một lần khi rảnh hoặc sớm hơn khi phát hiện cập nhật. Khi mất kết nối, kiểm tra thời điểm đồng bộ thành công tại chân cửa sổ.

Trên macOS, token ClickUp được lấy từ Keychain một lần cho mỗi phiên NeuraTask. Nếu bạn từ chối hộp thoại, bấm **Đồng bộ** để thử lại. Bản build ký ad hoc có thể khiến macOS hỏi lại sau khi cập nhật. `package-macos.sh` tự dùng danh tính ký cục bộ nếu tệp `~/Library/Application Support/TaskBotTHS/macos-signing-identity` chứa dấu vân tay SHA-1 của chứng chỉ trong Keychain. Có thể đặt `NEURATASK_CODESIGN_IDENTITY` để dùng danh tính khác. Chứng chỉ tự ký dùng cho bản build trên máy đã cấu hình. Nếu phát hành cho máy khác, dùng danh tính Developer ID và quy trình công chứng của Apple.

### Tester và trạng thái từng task

Bot lấy các trạng thái từ List hiện tại của task. Chọn **Xem trạng thái ClickUp** để chọn riêng trạng thái bắt đầu và hoàn tất. Nếu không xác định được cặp trạng thái rõ ràng, bot dừng trước khi chạy và yêu cầu chọn. Bot không sửa deadline.

Khi gửi câu hỏi, bot dùng trường người dùng Tester, QA hoặc Người kiểm thử nếu xác định được đúng một người khác tài khoản đang kết nối. Nếu thiếu người nhận hoặc cần đổi, nhập ID trên chính task trước khi gửi. Bot không tự gán người tạo task.

## Build APK bằng Agent

Khi chọn repo trong **Dự án → Tổng quan**, NeuraTask thử nhận diện **Mobile Android**, **Frontend web** hoặc **Backend** từ cấu hình trong repo. Repo thiếu dấu hiệu rõ hoặc có nhiều loại dự án sẽ hiện **Chưa xác định** và vẫn có thể lưu liên kết. Dùng **Chỉnh loại dự án** khi cần. Android dùng quy trình build APK. Frontend web và Backend chạy Review riêng trước. Sau khi Review đạt, bấm **Build web và chạy QA** hoặc **Deploy local và chạy QA** theo loại dự án.

Frontend web và Backend dùng script `.ps1` hoặc `.sh` trong repo, chạy trong worktree đã Review. Script Backend cần đưa service lên nền, trả mã thoát khi hoàn tất và phục vụ URL kiểm tra local. Ví dụ dùng `http://127.0.0.1:8080/health`. NeuraTask chờ HTTP 2xx rồi Agent QA chạy curl hoặc bộ test API theo kịch bản. Dùng dữ liệu test và bỏ qua các thư mục build sinh ra trong Git. Không cấu hình script production cho luồng kiểm thử local.

Với Frontend web và Backend, sau khi lưu liên kết, vào **Dự án → Môi trường** để thêm và chọn profile cho task mới. Mỗi profile có thể lưu máy chủ, user, DB, môi trường, service và URL health check local riêng. Mật khẩu và các biến bổ sung dạng JSON được lưu trong kho bảo mật hệ điều hành. Để trống ô bí mật khi sửa nếu muốn giữ giá trị đã lưu.

Nhập host và cổng riêng cho server và DB, lưu profile rồi bấm **Kiểm tra kết nối**. NeuraTask thử TCP đồng thời cho hai đích và hiển thị kết quả riêng. Phép thử kiểm tra mạng và cổng. Việc xác thực tài khoản và kiểm tra database thực tế vẫn do script hoặc bộ test của dự án thực hiện.

Script build web hoặc deploy backend nhận các biến `NEURATASK_PROFILE`, `NEURATASK_SERVER_HOST`, `NEURATASK_SERVER_USER`, `NEURATASK_SERVER_PASSWORD`, `NEURATASK_DB_HOST`, `NEURATASK_DB_NAME`, `NEURATASK_DB_USER`, `NEURATASK_DB_PASSWORD`, `NEURATASK_ENVIRONMENT`, `NEURATASK_SERVICE` cùng các biến bổ sung. Backend nhận thêm `NEURATASK_HEALTH_URL`. Profile cung cấp dữ liệu cho script của dự án. Việc SSH hoặc kết nối DB do script được cấu hình thực hiện.

Khi repo được nhận diện là **Mobile Android**, vào **Build & Deploy** để xem hoặc chỉnh thư mục đầu ra APK. Ví dụ, Android thường dùng `app/build/outputs/apk/debug` và Flutter dùng `build/app/outputs/flutter-apk`. Bấm **Quét ADB** và thêm các máy được dùng để QA, hoặc nhập các serial cách nhau bằng dấu phẩy. Với thiết bị đã ghép đôi qua Wi-Fi, nhập IP và cổng kết nối rồi bấm **Kết nối Wi-Fi**. Có thể lọc chỉ hiện các máy đã kết nối. Nếu app cần đường dẫn ADB riêng, nhập đường dẫn đầy đủ đến tệp thực thi. Lưu liên kết để áp dụng danh sách.

Khi bạn bật **Tự thực thi task đã phân tích rõ**, lần đồng bộ có thể khởi chạy task đủ căn cứ. Nếu phân tích còn thiếu thông tin hoặc workflow ClickUp chưa rõ, task cần xử lý trước khi chạy. Với task “làm giống vai trò khác”, Agent tìm luồng gốc trong mã nguồn và đối chiếu phần dùng lại cùng quyền của vai trò đích.

Ở bước **Review & QA**, chọn một máy trong mục **Thiết bị QA** hoặc để app tự chọn. Tự chọn lấy máy đầu tiên đã kết nối và khởi động xong theo thứ tự trong danh sách dự án. Khi bạn chỉ định một máy, QA chờ xử lý nếu máy đó chưa sẵn sàng. Agent build bản kiểm thử trong worktree, NeuraTask cài APK bằng đúng serial và Agent QA mở ứng dụng, thực hiện từng tình huống trong mô tả rồi đối chiếu kết quả quan sát với yêu cầu. Khi QA đạt, Agent build một APK mới để gửi tester. Sau khi ClickUp xác nhận tệp, task chuyển sang **Chờ tester xác nhận**. Khi tester chuyển task sang **Closed** trên ClickUp, NeuraTask kiểm tra nhánh task để tạo PR. Nếu task có yêu cầu sửa mới, vòng sửa tiếp tục trên cùng worktree.

Trong chi tiết task, tab **Kịch bản QA** dùng một tệp Markdown UTF-8 (.md) đính kèm trên ClickUp. NeuraTask tự chọn nếu chỉ thấy một tệp .md. Nếu có nhiều tệp .md, chọn tệp kịch bản cần dùng. Dùng nút **Sao chép gợi ý kịch bản .md** hoặc [xem mẫu](docs/mau-kich-ban-qa.md). Mỗi ca nên có thao tác và kết quả quan sát được. Có thể trình bày bằng đoạn văn, danh sách hoặc bảng, thêm mục tiêu, điều kiện chuẩn bị và dữ liệu mẫu khi cần.

Review trích các ca và QA dùng đúng phiên bản tệp để ghi bằng chứng. Khi thiếu chi tiết khiến một ca không thể kiểm chứng, Agent soạn câu hỏi cụ thể để bạn duyệt. Ghi chú và các tệp đính kèm khác vẫn dùng được làm thông tin tham khảo.

Với dự án Backend hoặc dự án giao việc soạn kịch bản cho Dev, bật **Dùng kịch bản QA do Dev soạn** trong tab **Review & QA** của dự án. Agent lập trình có thể tạo bản nháp trong tab **Kịch bản QA** sau khi sửa code. Dev có thể tự viết hoặc chỉnh sửa kịch bản trước khi bấm **Chạy Review và QA**. Review đối chiếu kịch bản với mục tiêu đã thống nhất, còn QA kiểm chứng trên môi trường test của dự án. Thiếu kịch bản hoặc bằng chứng thì task chờ Dev xử lý. Cấu hình được lưu trong task khi bắt đầu thực thi.

Khi dùng Claude CLI, NeuraTask cấp quyền theo lượt chạy cho các lệnh Gradle `assemble…`, Flutter `build apk` và thao tác ADB cơ bản trên thiết bị QA đã chọn. Claude vẫn áp dụng các quy tắc hỏi quyền hoặc từ chối đã cấu hình. Thiết bị phải cấp quyền gỡ lỗi ADB trước khi dùng.

Nếu Review hoặc QA chưa đạt, xem báo cáo rồi chọn **Sửa tiếp** hoặc **Build APK khi QA chưa đạt**. Gửi APK trong trường hợp này cần xác nhận và được ghi vào nhật ký. Sau khi ClickUp xác nhận APK hoặc ZIP, app cập nhật EST và ưu tiên trạng thái **Complete/Completed** của List. Nếu List thiếu trạng thái này, app dùng trạng thái kiểm thử phù hợp hoặc trạng thái đang làm. Task tiếp tục chờ tester xác nhận.

CLI tùy chỉnh nhận `action=build_apk`, `apk_dir`, `id`, `purpose`, `instruction` và trả `status` cùng `message`. Kết quả QA cần có `goals` gồm từng `goal`, `passed` và `evidence`. QA trên thiết bị trả thêm `device_result` với `serial`, `steps` và `observed`. NeuraTask kiểm tra APK mới, AndroidManifest.xml và SHA-256 trước khi gửi.

## Tài khoản và kiểm thử theo vai trò

Trong tab **Review & QA** của dự án, để trống **Bộ test tùy chọn** và nhập kịch bản hoặc đường dẫn tài liệu trong repo vào **Hướng dẫn test theo vai trò**. Ví dụ, nhập “Đọc docs/qa.md và kiểm tra quyền duyệt đơn của Manager”. Lưu liên kết. Nếu đã lưu vai trò trong **Tài khoản test**, Agent QA tự tìm tài liệu ngay cả khi ô hướng dẫn trống.

Khi có hướng dẫn hoặc vai trò và không có bộ test ngoài, task mới tự chạy bước QA kể cả khi tùy chọn QA chung đang tắt. Agent QA dựa vào yêu cầu task và thay đổi trong Git để chỉ kiểm tra chức năng đã sửa, các luồng chịu ảnh hưởng trực tiếp và vai trò liên quan. Nếu không thể chạy riêng các test cần thiết, Agent phải báo lý do và dừng. Không nhập thông tin đăng nhập vào hướng dẫn.

CLI JSON tùy chỉnh cần hỗ trợ yêu cầu QA riêng, trả về `passed`, `message` và mảng `role_results` gồm `role`, `applicable`, `passed`, `evidence`. Vai trò ngoài phạm vi có `applicable=false`, `passed=false` và lý do trong `evidence`. Thiếu môi trường hoặc không thể đăng nhập với vai trò liên quan là lỗi kiểm thử.

Nếu cần dùng trực tiếp tài khoản trong kho bảo mật, chọn tệp thực thi kiểm thử đáng tin cậy ngoài repo ở ô **Bộ test tùy chọn** rồi lưu liên kết. Nhập lại cùng tên vai trò để cập nhật. Cần xóa tài khoản trước khi gỡ liên kết. Chỉ dùng tài khoản staging có quyền tối thiểu.

Bộ test chạy trong worktree của task, nhận một đối tượng JSON qua stdin với ba trường `role`, `username`, `password`. Bộ test phải tự đăng nhập và kiểm tra đúng quyền, trả mã 0 nếu thành công và khác 0 nếu không đạt. Không ghi dữ liệu đầu vào ra file hoặc log. Ứng dụng bỏ qua stdout và stderr của bộ test. Thông tin đăng nhập không đi qua tham số lệnh hay JSON của agent. Tệp thực thi được kiểm tra SHA-256 trước khi lấy bí mật. Nếu thay đổi bộ test, kiểm tra rồi lưu lại cho task mới. Với phiên đang chạy, khôi phục đúng bản đã duyệt.

Dữ liệu tài khoản được lưu trong kho bí mật hệ điều hành. SQLite chứa cấu hình, dữ liệu task, bình luận, đầu ra CLI và nhật ký không mã hóa. Trên macOS, dữ liệu ở ~/Library/Application Support/TaskBotTHS. Không đưa bí mật vào mô tả, bình luận, log hay Markdown. Bộ lọc mẫu không thể phát hiện mọi loại bí mật. CLI và bộ test chạy với quyền người dùng. Worktree không cô lập mã độc.

Ví dụ Markdown

    ## Vai trò
    QA đọc báo cáo. Finance duyệt báo cáo. Kiểm tra cả trường hợp bị từ chối.
    ## Kiểm thử
    Chạy kiểm thử phân quyền trên staging. Báo rõ các case đã chạy.
    ## Review
    Kiểm tra diff, quyền truy cập, tương thích dữ liệu và lỗi hồi quy.

## Phân tích và thực thi

Trong **Dự án**, bấm **Sao chép mẫu task** rồi dán vào mô tả ClickUp. Thay các gợi ý trong ngoặc vuông và xóa mục không cần dùng. [Mẫu task ClickUp](docs/mau-task-clickup.md) là tùy chọn. Tiêu đề hoặc mô tả tự do đã rõ mục tiêu vẫn đủ để phân tích.

Ví dụ, “Phí vận chuyển hiện là 30.000 đồng. Cửa hàng khác thu 20.000 đồng” chỉ nêu hiện trạng và thông tin tham khảo. Claude cần hỏi mức phí mong muốn. Nếu bổ sung “Miễn phí cho đơn trên 500.000 đồng, các đơn còn lại giữ nguyên”, Agent có thể đề xuất kiểm tra hai trường hợp đơn đúng 500.000 đồng và đơn vượt ngưỡng.

Chế độ Claude tách hiện trạng, kết quả mong muốn và thông tin tham khảo. Với quy tắc nghiệp vụ chưa được nêu rõ, Claude phải đối chiếu mã nguồn của đúng vai trò và luồng xử lý. NeuraTask kiểm tra đoạn trích có trong tệp được dẫn và hiển thị vị trí trong báo cáo. Claude đánh giá ý nghĩa của đoạn mã. Khi thiếu căn cứ hoặc còn mâu thuẫn, task chờ xác nhận. Thông báo ưu tiên một câu hỏi, báo cáo liệt kê các điểm còn lại. Quét cục bộ chỉ so khớp từ khóa. Dùng **Phân tích với CLI** để kiểm tra nghiệp vụ.

Khi phân tích xong task thuộc dự án đã liên kết, NeuraTask hiện kết quả trong ứng dụng và trên Pet nổi. Nếu thiếu thông tin, thông báo nêu câu hỏi cần làm rõ. Nếu task sẵn sàng, bạn có thể bấm **Thực thi nhanh** để chạy với cùng các bước kiểm tra như nút **Thực thi**. Bạn có thể xem lại kết quả trong mục **Thông báo**.

- Mặc định quét tệp nguồn cục bộ bằng từ khóa, giới hạn 500 KB mỗi tệp, cần người dùng kiểm tra nghiệp vụ. Khi bật phân tích AI, NeuraTask gửi yêu cầu, ghi chú, ngữ cảnh, trao đổi và tệp ClickUp được hỗ trợ. Claude CLI chạy trong thư mục dự án đã liên kết và tự tìm mã, tài liệu và bài kiểm thử liên quan qua `Read`, `Glob`, `Grep`. Nội dung Claude đọc có thể được gửi đến dịch vụ AI, kể cả thay đổi chưa commit. NeuraTask không chọn trước trích đoạn mã. Phân tích và chat tiếp nối dùng `--safe-mode`, không cấp công cụ sửa tệp, chạy lệnh hay MCP. ID phiên phân tích được lưu để tiếp tục trao đổi. Không tự chuyển sang quét từ khóa nếu Claude gặp lỗi.
- **Thông tin bổ sung của tôi** cho phép nhập nhiều dòng trước khi thực thi. **Lưu riêng** lưu vào SQLite trên máy. **Lưu và phân tích lại** lưu trước rồi phân tích với thông tin mới. Nếu phân tích lỗi, ghi chú vẫn còn. Khi dùng Claude, ghi chú được truyền cho Agent. NeuraTask không nối nội dung này vào mô tả ClickUp. Khi Agent đặt câu hỏi, nhập câu trả lời riêng và chọn **Trả lời Agent và tiếp tục** để tiếp tục phiên thay vì gửi câu hỏi lên ClickUp.
- **Thực thi** giữ nguyên hạn ClickUp, tạo worktree, yêu cầu ClickUp xác nhận trạng thái rồi khởi chạy CLI. CLI nhận mô tả, ghi chú, báo cáo, tên vai trò, các bình luận đã lọc và tệp được hỗ trợ khi dùng Claude CLI. Claude Code chạy ở chế độ acceptEdits. CLI có thể dùng dịch vụ bên ngoài. Chỉ cấu hình dự án và lệnh tin cậy.
- **Chờ kỹ thuật** nhận chỉ thị trực tiếp. **Duyệt câu hỏi** cho phép xem nội dung trước khi gửi. Chỉ nhận phản hồi từ ID tester đúng luồng. Mặc định cần xác nhận thủ công. Tùy chọn tự tiếp tục áp dụng khi đồng bộ định kỳ hoặc nhấn Đồng bộ.
- Khi CLI báo đã test và review, ứng dụng chạy thêm bộ test cho từng vai trò đã lưu. Không cấu hình vai trò thì chỉ có kết quả tự báo cáo của CLI. Xem diff tại worktree, kiểm tra bằng chứng test rồi **Bàn giao tester**, **Build và gửi APK** hoặc **Yêu cầu sửa tiếp**, tùy giai đoạn.
- Với Android, bot bàn giao sau khi build tệp mới và xác nhận ID đính kèm; tester đóng task trên ClickUp. Quy tắc ước lượng nội bộ hiện dùng mặc định thử nghiệm, chưa có bộ quy tắc riêng từng dự án.

Khi ClickUp xác nhận **Closed** sau bàn giao, NeuraTask chuyển toàn bộ tệp trong mục đính kèm của task vào Thùng rác ClickUp để giải phóng dung lượng. Bot lưu ID bản đã bàn giao trước khi dọn để giữ căn cứ cho PR. Nếu ClickUp chưa xác nhận đã dọn hết, bot kiểm tra lại khi đồng bộ.

## Pull request sau khi tester đóng task

Khi ClickUp xác nhận **Closed**, NeuraTask so sánh worktree với phiên bản đã bàn giao. Nếu nhánh task thực sự có thay đổi, bot commit, push nhánh task và tạo PR nháp vào nhánh gốc. **Mở PR** có trong chi tiết task và thông báo. Trên Bitbucket hoặc GitHub, bạn có thể xem thay đổi, đánh dấu PR sẵn sàng rồi merge. Nếu Git hoặc dịch vụ PR trả lỗi, xem chi tiết trong task rồi chọn **Thử lại tạo PR** sau khi xử lý. APK được bàn giao trước khi dùng phiên bản này có thể thiếu thông tin để xác minh mã nguồn.

Git sử dụng quyền fetch và push đã cấu hình cho `origin`. NeuraTask thử lấy token PR từ trình quản lý thông tin đăng nhập Git. Với Bitbucket Cloud, có thể lưu API token có quyền đọc và tạo PR tại **Dự án → Tích hợp → Pull request Bitbucket**. Token được lưu trong kho bảo mật hệ điều hành. Khi chạy app từ terminal, có thể cấu hình `NEURATASK_BITBUCKET_TOKEN` cho Bitbucket hoặc `GH_TOKEN` / `GITHUB_TOKEN` cho GitHub.

## Khôi phục

Sau khi mở lại, lọc **Cần tôi xử lý**, kiểm tra tiến trình cũ đã dừng và worktree, sau đó tiếp tục bước đang dở. SQLite lưu bước hiện tại, hạn đọc từ ClickUp, câu trả lời, ID phiên Claude nếu CLI trả về và từng vai trò đã đạt. Phiên CLI bị dừng trước khi trả kết quả không thể khôi phục đầy đủ. Khi chưa rõ kết quả POST, chọn **Kiểm tra lại trên ClickUp**. Chỉ xác nhận chưa gửi sau khi đã đối chiếu thủ công. Bot sẽ kiểm tra lại trước khi mở khóa. Nếu không xác minh được, bot giữ trạng thái chờ. Không có bảo đảm gửi đúng một lần khi nhà cung cấp chưa trả dữ liệu nhất quán.

## CLI tùy chỉnh và kiểm tra mã

Tệp thực thi tên claude được dùng theo giao thức Claude Code. CLI khác nhận JSON qua stdin và trả một JSON duy nhất qua stdout, ví dụ

    {"status":"review","message":"Kết quả theo vai trò và review","tests_passed":true,"reviewed":true}

Dùng status tech hoặc business khi gặp vướng mắc. CLI tùy chỉnh nhận lại ngữ cảnh qua previous, answer và worktree. Cần Git, Rust stable. Chạy `cargo fetch --locked`, `cargo test --locked` và `cargo run --locked`. Đóng gói macOS bằng `sh package-macos.sh`. Windows dùng `cargo build --release --locked`. Bản Windows chưa được biên dịch hoặc chạy thử trên máy này.

## Tệp và trao đổi trên ClickUp

Khi phân tích, NeuraTask lấy thông tin task, tối đa 10 bình luận mới và các luồng có phản hồi. Khi Claude thực thi hoặc tiếp tục phiên, ứng dụng lấy lại dữ liệu, ưu tiên luồng hỏi đáp với tester đã chọn. Tối đa 15 bình luận đã lọc được đưa vào ngữ cảnh. Phản hồi chỉ có tệp cũng được ghi nhận nếu đúng tester. Chế độ phân tích cục bộ chỉ lấy bình luận và tên tệp.

Claude CLI nhận PNG, JPEG, GIF, WebP, PDF và tệp văn bản UTF-8 (TXT, MD, CSV, JSON, LOG). Tối đa 6 lượt tải, mỗi tệp 4 MiB, tổng 8 MiB, mỗi văn bản 64.000 byte. NeuraTask kiểm tra máy chủ tệp HTTPS của ClickUp, không chuyển token API cho máy chủ tệp hoặc theo liên kết chuyển hướng. Tệp riêng tư yêu cầu xác thực, video và tệp chưa hỗ trợ có thể được bỏ qua. Xem từng kết quả tại **Trao đổi và tệp ClickUp**. “Đã gửi Claude” xác nhận nội dung đã chuyển qua CLI, không bảo đảm Claude hiểu mọi chi tiết.

Tệp được chuyển qua stdin, không lưu nội dung nhị phân hay URL tải trong SQLite. Claude có thể lưu ngữ cảnh trong phiên lập trình. Bình luận, tên tệp và báo cáo vẫn lưu trên máy. Chỉ dùng trên dự án được phép gửi dữ liệu cho Claude. Không đưa thông tin bí mật vào tệp hoặc ảnh.

Giao diện dùng [Be Vietnam Pro](https://github.com/google/fonts/tree/main/ofl/bevietnampro) ở ba độ đậm Regular, Medium và SemiBold. Phông chữ được nhúng trong ứng dụng theo [SIL Open Font License 1.1](assets/fonts/OFL.txt).
