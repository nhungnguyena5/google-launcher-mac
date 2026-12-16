# Google Launcher (macOS)

Launcher trên menu bar cho các dịch vụ Google. Phím tắt: Option + G.

## Cài đặt (không bị macOS chặn)

Mở Terminal (Cmd + Space, gõ "Terminal") và dán:

```bash
curl -fsSL https://raw.githubusercontent.com/nhungnguyena5/google-launcher-mac/main/install.sh | bash
```

Cập nhật về sau: bấm "Kiểm tra cập nhật" trong app, hoặc chạy lại lệnh trên.

## Lối tắt tùy biến

- Bấm 📌 trên bảng để ghim, rồi **kéo link từ trình duyệt** (thanh địa chỉ, tab, hoặc link trong trang) thả vào bảng. Tên và logo trang được lấy tự động.
- Kéo file **.app** từ Finder/Applications vào bảng để thêm ứng dụng (lấy icon của app).
- Bấm ô **Thêm** để dán link. Chuột phải vào ô bất kỳ để đổi tên, đổi logo, hoặc xóa.
- Kéo ô để sắp xếp. Dữ liệu lưu ở `~/Library/Application Support/GoogleLauncher/`.

Bản ổn định cũ (không có lối tắt tùy biến) nằm ở nhánh `backup-v0.1.13` và release v0.1.13.
