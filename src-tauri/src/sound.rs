use std::io::Cursor;

/// Chuông nhúng sẵn trong binary, khoảng 50 KB.
static CHIME: &[u8] = include_bytes!("../sounds/chime.wav");

/// Phát chuông trên thread riêng. Chỉ mở thiết bị âm thanh khi phát rồi đóng ngay,
/// nên lúc idle app không giữ audio stream nào.
pub fn play_chime(volume: f32) {
    let volume = volume.clamp(0.0, 1.0);
    if volume == 0.0 {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("chime".into())
        .spawn(move || {
            let Ok((_stream, handle)) = rodio::OutputStream::try_default() else {
                return;
            };
            let Ok(sink) = rodio::Sink::try_new(&handle) else {
                return;
            };
            let Ok(source) = rodio::Decoder::new(Cursor::new(CHIME)) else {
                return;
            };
            sink.set_volume(volume);
            sink.append(source);
            sink.sleep_until_end();
        });
}
