"""Sinh tiếng chuông WAV và bộ icon Calendar Callofdragons. Chạy: python3 scripts/make_assets.py"""
import math, struct, wave, sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent

def chime(path: Path, rate=22050):
    # Hai nốt A5 -> E6, tắt dần kiểu chuông nhỏ; thêm bội âm nhẹ cho ấm
    notes = [(0.00, 880.0), (0.16, 1318.5)]
    dur = 1.1
    n = int(rate * dur)
    out = []
    for i in range(n):
        t = i / rate
        s = 0.0
        for start, f in notes:
            if t < start: continue
            u = t - start
            env = math.exp(-u * 4.2) * min(1.0, u / 0.006)
            s += env * (math.sin(2*math.pi*f*u) + 0.25*math.sin(2*math.pi*2*f*u) + 0.08*math.sin(2*math.pi*3*f*u))
        s *= 0.32
        fade = min(1.0, (dur - t) / 0.08)
        out.append(int(max(-1.0, min(1.0, s * fade)) * 32767))
    with wave.open(str(path), "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(rate)
        w.writeframes(b"".join(struct.pack("<h", v) for v in out))

# ---------- Icon ----------
# Nguồn: icon-source/icon.png (hình tự vẽ, không lấy từ game).
SOURCE = root / "icon-source" / "icon.png"


def _square(src, size: int, fill: float):
    """Cắt sát phần có hình (bỏ viền trong suốt), đặt giữa khung vuông trong suốt, chiếm `fill` cạnh khung.
    Ảnh không vuông cũng ra icon cân, không méo."""
    from PIL import Image
    im = src.convert("RGBA")
    im = im.crop(im.split()[3].getbbox())
    side = round(size * fill)
    scale = side / max(im.size)
    w, h = max(1, round(im.width * scale)), max(1, round(im.height * scale))
    im = im.resize((w, h), Image.LANCZOS)
    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    out.alpha_composite(im, ((size - w) // 2, (size - h) // 2))
    return out


def _muted(im):
    """Bản khay khi tạm tắt nhắc: xám theo độ sáng, mờ còn 55%."""
    from PIL import Image
    r, g, b, a = im.split()
    gray = Image.merge("RGB", (r, g, b)).convert("L")
    return Image.merge("RGBA", (gray, gray, gray, a.point(lambda v: round(v * 0.55))))


def icons():
    from PIL import Image
    src = Image.open(SOURCE)
    # Icon app 1024px (nguồn cho `tauri icon`): chừa ~6% lề như icon Windows thường có
    _square(src, 1024, 0.88).save(root / "app-icon.png")
    # Khay hệ thống 32px: lấp gần kín để còn đọc được ở 16px
    tray = _square(src, 32, 0.97)
    tray.save(root / "src-tauri/icons/tray.png")
    _muted(tray).save(root / "src-tauri/icons/tray-muted.png")
    # Logo nhỏ trên thanh tiêu đề cửa sổ lịch (hiện 18px, vẽ 2x cho màn hình HiDPI)
    _square(src, 36, 0.97).save(root / "src/assets/logo.png", optimize=True)
    # Avatar cho Discord webhook / bot Telegram: nền navy của app để nổi trên giao diện sáng lẫn tối
    av = Image.new("RGBA", (512, 512), (27, 37, 57, 255))
    av.alpha_composite(_square(src, 512, 0.68))  # avatar bị cắt tròn: chừa lề để góc thanh vàng không bị cụt
    av = av.convert("RGB")
    av.save(root / "icon-source/avatar-512.png", optimize=True)
    # Telegram setMyProfilePhoto nhận ảnh tĩnh JPEG
    av.save(root / "icon-source/avatar-512.jpg", quality=92)
    # Bản mặc định để BUILD_WINDOWS.bat reset-icon quay về
    for f in ("app-icon.png",):
        Image.open(root / f).save(root / "scripts/icon-default" / f)
    for f in ("tray.png", "tray-muted.png"):
        Image.open(root / "src-tauri/icons" / f).save(root / "scripts/icon-default" / f)


chime(root / "src-tauri/sounds/chime.wav")
icons()
print("ok")
