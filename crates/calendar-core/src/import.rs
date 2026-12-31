//! Nhập lịch từ file JSON (định dạng `calendar_import: 1`, bản cũ ghi `moc_import: 1` vẫn đọc được), ví dụ file Claude soạn từ ảnh chụp sự kiện game.
//!
//! App đọc file trong thư mục hộp thư (xem `src-tauri/src/inbox.rs`), gọi [`apply`] rồi ghi báo cáo.
//! Mỗi mục độc lập: mục lỗi không chặn các mục khác. Nhập lại cùng file không tạo trùng
//! (bỏ qua sự kiện cùng server + cùng tên + cùng giờ bắt đầu).

use serde::{Deserialize, Serialize};

use crate::model::*;
use crate::{Db, Error, Result};

pub const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, Deserialize)]
pub struct ImportFile {
    /// Phải bằng [`FORMAT_VERSION`]. File soạn cho bản "Mốc" cũ dùng khóa `moc_import`.
    #[serde(alias = "moc_import")]
    pub calendar_import: u32,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub items: Vec<ImportItem>,
    #[serde(default)]
    pub notes: Vec<ImportNote>,
}

/// Server được nhắc tới bằng mã (`991`, `S1`) hoặc tên; chưa có thì tạo mới.
#[derive(Debug, Clone, Deserialize)]
pub struct ServerRef {
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    /// Chỉ dùng khi phải tạo server mới. Call of Dragons: 0 (UTC).
    #[serde(default)]
    pub utc_offset_min: Option<i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ImportItem {
    pub server: ServerRef,
    pub title: String,
    /// Giờ bắt đầu, ISO 8601 có múi giờ: `2026-12-31T00:00:00Z` hoặc `2026-12-31T07:00:00+07:00`.
    pub start: String,
    #[serde(default)]
    pub duration_min: i32,
    #[serde(default)]
    pub recurrence: Option<Recurrence>,
    /// Ngừng lặp sau mốc này (ISO 8601).
    #[serde(default)]
    pub until: Option<String>,
    /// Phút nhắc trước giờ; bỏ trống thì dùng mặc định trong Cài đặt.
    #[serde(default)]
    pub remind_offsets: Option<Vec<i32>>,
    #[serde(default)]
    pub is_major: bool,
    #[serde(default)]
    pub note: Option<String>,
    /// Gửi Telegram (mặc định bật).
    #[serde(default)]
    pub notify_telegram: Option<bool>,
    /// Gửi vào kênh Discord: bỏ trống = theo cờ của server.
    #[serde(default)]
    pub notify_discord: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ImportNote {
    pub server: ServerRef,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ReportLine {
    pub title: String,
    pub server: String,
    pub start_utc: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct ImportReport {
    pub ok: bool,
    pub created: Vec<ReportLine>,
    pub skipped: Vec<ReportLine>,
    pub errors: Vec<String>,
    pub servers_created: Vec<String>,
    /// Luôn 0 từ 0.6.0 (bỏ ghi chú server); giữ field cho skill đọc báo cáo kiểu cũ.
    pub notes_created: usize,
    /// Số ghi chú server trong file bị bỏ qua (0.6.0 chỉ còn ghi chú gắn với sự kiện, qua `note`).
    pub notes_skipped: usize,
}

/// Áp một file nhập vào DB. Lỗi đọc DB làm hỏng cả lượt thì trả `Err`; lỗi từng mục nằm trong báo cáo.
pub fn apply(db: &mut Db, file: &ImportFile, now: Ms) -> Result<ImportReport> {
    if file.calendar_import != FORMAT_VERSION {
        return Err(Error::Invalid(format!(
            "calendar_import = {}, app này chỉ đọc bản {FORMAT_VERSION}",
            file.calendar_import
        )));
    }
    let mut report = ImportReport::default();

    for item in &file.items {
        let label = format!("\"{}\"", item.title.trim());
        let server = match resolve_server(db, &item.server, now, &mut report) {
            Ok(s) => s,
            Err(e) => {
                report.errors.push(format!("{label}: {e}"));
                continue;
            }
        };
        let start = match parse_time(&item.start) {
            Ok(t) => t,
            Err(e) => {
                report.errors.push(format!("{label}: giờ bắt đầu {e}"));
                continue;
            }
        };
        let until = match item.until.as_deref().map(parse_time).transpose() {
            Ok(t) => t,
            Err(e) => {
                report.errors.push(format!("{label}: until {e}"));
                continue;
            }
        };
        let line = ReportLine {
            title: item.title.trim().to_owned(),
            server: format!("{} {}", server.code, server.name),
            start_utc: format_utc(start),
            event_id: None,
            reason: None,
        };

        let duplicate = db.list_events()?.into_iter().find(|e| {
            e.server_id == server.id
                && e.start_utc == start
                && e.title.trim().to_lowercase() == item.title.trim().to_lowercase()
        });
        if let Some(e) = duplicate {
            report.skipped.push(ReportLine {
                event_id: Some(e.id),
                reason: Some("đã có trong lịch".into()),
                ..line
            });
            continue;
        }

        // remind_offsets / notify_* của file cũ bị bỏ qua: luật 0.6.0 nhắc trước 5 phút, kênh theo Cài đặt
        let draft = EventDraft {
            server_id: server.id,
            title: item.title.trim().to_owned(),
            start_utc: start,
            duration_min: item.duration_min,
            recurrence: item.recurrence.clone(),
            until_utc: until,
            remind_offsets: vec![LEAD_MIN],
            sound: true,
            is_major: item.is_major,
            notify_telegram: true,
            notify_discord: None,
        };
        match db.create_events(std::slice::from_ref(&draft), now) {
            Ok(ids) => {
                let id = ids[0];
                if let Some(note) = item.note.as_deref().filter(|n| !n.trim().is_empty()) {
                    db.set_event_note(id, note, now)?;
                }
                report.created.push(ReportLine {
                    event_id: Some(id),
                    ..line
                });
            }
            Err(e) => report.errors.push(format!("{label}: {e}")),
        }
    }

    // Ghi chú server đã bỏ ở 0.6.0: không tạo, chỉ đếm để báo cáo
    report.notes_skipped = file
        .notes
        .iter()
        .filter(|n| !n.body.trim().is_empty())
        .count();

    report.ok = report.errors.is_empty();
    Ok(report)
}

/// Tìm server theo mã (không phân biệt hoa thường), rồi theo tên, rồi tên có chứa mã (vd "991 Main" cho "991").
/// Không thấy thì tạo mới với màu chưa dùng.
fn resolve_server(db: &Db, r: &ServerRef, now: Ms, report: &mut ImportReport) -> Result<Server> {
    let code = r
        .code
        .as_deref()
        .map(|c| c.trim().trim_start_matches('#').to_uppercase())
        .filter(|c| !c.is_empty());
    let name = r.name.as_deref().map(str::trim).filter(|n| !n.is_empty());
    if code.is_none() && name.is_none() {
        return Err(Error::Invalid("thiếu mã hoặc tên server".into()));
    }
    let servers = db.list_servers()?;
    let lower = |s: &str| s.to_lowercase();
    let found = code
        .as_ref()
        .and_then(|c| servers.iter().find(|s| s.code.eq_ignore_ascii_case(c)))
        .or_else(|| name.and_then(|n| servers.iter().find(|s| lower(&s.name) == lower(n))))
        .or_else(|| {
            code.as_ref().and_then(|c| {
                servers.iter().find(|s| {
                    s.name
                        .split(|ch: char| !ch.is_alphanumeric())
                        .any(|w| w.eq_ignore_ascii_case(c))
                })
            })
        });
    if let Some(s) = found {
        return Ok(s.clone());
    }

    let code = match code {
        Some(c) => c.chars().take(4).collect::<String>(),
        None => name
            .unwrap_or_default()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(4)
            .collect::<String>()
            .to_uppercase(),
    };
    let used: Vec<&str> = servers.iter().map(|s| s.color.as_str()).collect();
    let color = SERVER_COLORS
        .iter()
        .find(|c| !used.contains(c))
        .unwrap_or(&SERVER_COLORS[servers.len() % SERVER_COLORS.len()]);
    let server = db.save_server(
        ServerInput {
            id: None,
            code: code.clone(),
            name: name.unwrap_or(&code).to_owned(),
            color: (*color).to_owned(),
            ..Default::default()
        },
        now,
    )?;
    report
        .servers_created
        .push(format!("{} {}", server.code, server.name));
    Ok(server)
}

// ---------- Thời gian ISO 8601 (không kéo thêm thư viện lịch) ----------

/// Số ngày từ 1970-01-01 tới ngày dương lịch y-m-d (thuật toán của Howard Hinnant).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        if m <= 2 {
            yoe + era * 400 + 1
        } else {
            yoe + era * 400
        },
        m,
        d,
    )
}

/// `YYYY-MM-DD[T ]HH:MM[:SS]` + `Z` / `±HH:MM` / `±HHMM`. Bắt buộc có múi giờ để không đoán nhầm.
pub fn parse_time(s: &str) -> Result<Ms> {
    let bad = || Error::Invalid(format!("'{s}' không đúng dạng 2026-12-31T00:00:00Z"));
    let s = s.trim();
    let num = |part: &str| part.parse::<i64>().map_err(|_| bad());
    let (date, rest) = s.split_at_checked(10).ok_or_else(bad)?;
    let mut dp = date.split('-');
    let (y, mo, d) = (
        num(dp.next().ok_or_else(bad)?)?,
        num(dp.next().ok_or_else(bad)?)?,
        num(dp.next().ok_or_else(bad)?)?,
    );
    let rest = rest.strip_prefix(['T', 't', ' ']).ok_or_else(bad)?;
    let zone_at = rest.find(['Z', 'z', '+', '-']).ok_or_else(bad)?;
    let (clock, zone) = rest.split_at(zone_at);
    let mut cp = clock.split(':');
    let h = num(cp.next().ok_or_else(bad)?)?;
    let mi = num(cp.next().ok_or_else(bad)?)?;
    let sec = cp
        .next()
        .map(|x| x.split('.').next().unwrap_or("0"))
        .map(num)
        .transpose()?
        .unwrap_or(0);
    if !(1..=12).contains(&mo)
        || !(1..=31).contains(&d)
        || !(0..=23).contains(&h)
        || !(0..=59).contains(&mi)
        || !(0..=59).contains(&sec)
    {
        return Err(bad());
    }
    let offset_min = match zone {
        "Z" | "z" => 0,
        z => {
            let sign = if z.starts_with('-') { -1 } else { 1 };
            let digits: String = z[1..].chars().filter(char::is_ascii_digit).collect();
            if digits.len() != 4 {
                return Err(bad());
            }
            sign * (num(&digits[..2])? * 60 + num(&digits[2..])?)
        }
    };
    Ok(((days_from_civil(y, mo, d) * 24 + h) * 60 + mi - offset_min) * MINUTE + sec * 1000)
}

/// Ms → `2026-12-31T00:00:00Z`.
pub fn format_utc(ms: Ms) -> String {
    let secs = ms.div_euclid(1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2026-12-30 00:00 UTC
    const D0: Ms = 1_798_588_800_000;

    fn file(json: &str) -> ImportFile {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn parses_iso_times_with_zone() {
        assert_eq!(parse_time("2026-12-30T00:00:00Z").unwrap(), D0);
        assert_eq!(parse_time("2026-12-30T07:00:00+07:00").unwrap(), D0);
        assert_eq!(
            parse_time("2026-12-30 07:30+0700").unwrap(),
            D0 + 30 * MINUTE
        );
        assert_eq!(parse_time("2026-12-29T19:00:00-05:00").unwrap(), D0);
        assert_eq!(parse_time("2027-01-01T00:00Z").unwrap(), D0 + 2 * DAY);
        assert!(
            parse_time("2026-12-30T07:00:00").is_err(),
            "thiếu múi giờ thì từ chối"
        );
        assert!(parse_time("30/12/2026 07:00Z").is_err());
        assert_eq!(
            format_utc(D0 + 2 * DAY + 90 * MINUTE),
            "2027-01-01T01:30:00Z"
        );
        assert_eq!(
            format_utc(parse_time("2024-02-29T23:59:59Z").unwrap()),
            "2024-02-29T23:59:59Z"
        );
    }

    #[test]
    fn creates_server_and_events_then_skips_duplicates() {
        let mut db = Db::open_in_memory().unwrap();
        let f = file(
            r##"{"calendar_import":1,"source":"test","items":[
              {"server":{"code":"991"},"title":"Hạn báo danh Pren Hynafol","start":"2027-01-02T00:00:00Z","remind_offsets":[1440,60],"is_major":true,"note":"Liên minh báo danh"},
              {"server":{"code":"#991"},"title":"Quay miễn phí Kinnara","start":"2026-12-31T00:00:00Z","recurrence":{"kind":"daily","every":1},"until":"2027-01-01T00:00:00Z"},
              {"server":{"code":"991"},"title":"Sai giờ","start":"mai 7h"}
            ],"notes":[{"server":{"code":"991"},"body":"Server chính"}]}"##,
        );
        let r = apply(&mut db, &f, D0).unwrap();
        assert_eq!(r.servers_created, ["991 991"]);
        assert_eq!(r.created.len(), 2);
        assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
        assert!(!r.ok);
        assert_eq!((r.notes_created, r.notes_skipped), (0, 1));
        assert!(
            db.list_notes().unwrap().is_empty(),
            "không tạo ghi chú server"
        );
        let evs = db.list_events().unwrap();
        // Luật 0.6.0: [1440, 60] trong file vẫn lưu thành nhắc trước 5 phút
        assert_eq!(evs[0].remind_offsets, [5]);
        assert!(evs[0].is_major);
        assert_eq!(evs[1].until_utc, Some(D0 + 2 * DAY));
        assert_eq!(
            db.event_notes()
                .unwrap()
                .get(&evs[0].id)
                .map(String::as_str),
            Some("Liên minh báo danh")
        );

        // Nhập lại: không tạo trùng sự kiện, server, ghi chú
        let again = apply(&mut db, &f, D0).unwrap();
        assert!(again.created.is_empty());
        assert_eq!(again.skipped.len(), 2);
        assert!(again.servers_created.is_empty());
        assert_eq!(again.notes_created, 0);
        assert_eq!(db.list_servers().unwrap().len(), 1);
    }

    #[test]
    fn matches_existing_server_by_code_name_or_number_in_name() {
        let mut db = Db::open_in_memory().unwrap();
        for (code, name) in [("S1", "1286 Main"), ("K9", "Farm phụ")] {
            db.save_server(
                ServerInput {
                    id: None,
                    code: code.into(),
                    name: name.into(),
                    color: "s1".into(),
                    utc_offset_min: 0,
                    ..Default::default()
                },
                D0,
            )
            .unwrap();
        }
        let f = file(
            r#"{"moc_import":1,"items":[
              {"server":{"code":"s1"},"title":"A","start":"2026-12-31T00:00:00Z"},
              {"server":{"name":"farm phụ"},"title":"B","start":"2026-12-31T00:00:00Z"},
              {"server":{"code":"1286"},"title":"C","start":"2026-12-31T00:00:00Z"}
            ]}"#,
        );
        let r = apply(&mut db, &f, D0).unwrap();
        assert!(r.ok && r.servers_created.is_empty(), "{r:?}");
        let servers: Vec<_> = r.created.iter().map(|l| l.server.as_str()).collect();
        assert_eq!(servers, ["S1 1286 Main", "K9 Farm phụ", "S1 1286 Main"]);
    }

    #[test]
    fn rejects_unknown_format_version() {
        let mut db = Db::open_in_memory().unwrap();
        assert!(apply(&mut db, &file(r#"{"calendar_import":2,"items":[]}"#), D0).is_err());
    }
}
