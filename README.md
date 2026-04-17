# ⏰ Đồng Hồ Rust — TUI Clock App

Ứng dụng đồng hồ terminal (TUI) viết bằng Rust với 3 chế độ:

| Tab | Tính năng |
|-----|-----------|
| 🕐 Đồng Hồ | Hiển thị giờ hiện tại dạng chữ số lớn + ngày tháng |
| ⏱ Đếm Giờ | Đồng hồ bấm giờ với tính năng ghi Lap |
| 🍅 Pomodoro | 25 phút làm việc / 5 phút nghỉ, progress bar |

## Cài đặt & Chạy

```bash
# Yêu cầu: Rust >= 1.75
# https://rustup.rs

git clone <repo>
cd clock-app
cargo run --release
```

## Phím tắt

| Phím | Tác dụng |
|------|----------|
| `Tab` / `→` | Chuyển tab tiếp theo |
| `←` / `Shift+Tab` | Chuyển tab trước |
| `Space` | Bắt đầu / Dừng (Đếm Giờ & Pomodoro) |
| `R` | Đặt lại (Đếm Giờ & Pomodoro) |
| `L` | Ghi Lap (Đếm Giờ) |
| `Q` / `Ctrl+C` | Thoát |

## Dependencies

```toml
ratatui   = "0.29"   # TUI framework
crossterm = "0.28"   # Terminal I/O
chrono    = "0.4"    # Thời gian
```
