// Lịch Kingdom: sự kiện Call of Dragons sắp tới từ feed công khai của Calendar Callofdragons (Cloudflare Worker).
// Giờ game là UTC+0; giờ VN = UTC + 7. Feed chỉ đọc, không mã: Quản trị bật/tắt và chọn server bằng WIDGET.bat trên PC.
const FEED = "https://calendar-callofdragons.example.workers.dev/widget/upcoming";
const SERVERS = ["Tất cả", "RFF 283", "VIE 991", "OTF 977", "GT 150", "VFF 1093"];
const settingsOf = ctx => ctx.settings ?? Object.fromEntries(Object.entries(widget.settings).map(([key, s]) => [key, s.default]));
const FULL = { maxWidth: "infinity", maxHeight: "infinity" };
const LEFT = { maxWidth: "infinity", frameAlign: "leading" };
const MIN = 60000, HOUR = 3600000, VN = 7 * HOUR, EVERY = 30;
// Màu badge server giống --s1 … --s8 của app PC; chữ trên badge luôn tối
const BADGE = { s1: "#F2B33D", s2: "#2FB8A6", s3: "#F0605D", s4: "#5B9BFF", s5: "#A88BFA", s6: "#8BC34A", s7: "#F27BB5", s8: "#5CC8E8" };
const system = ({ ground = { light: "#FFFFFF", dark: "#1F1F1F" }, well = { light: "#F4F4F4", dark: "#2C2C2C" }, ink = { light: "#1A1A1A", dark: "#EFEFEF" }, gray = { light: "#1A1A1AB3", dark: "#EFEFEFB3" }, accent = ink, muted = { light: "#1A1A1A9E", dark: "#EFEFEF8C" } } = {}) => {
  const t = (s, font, weight, o = {}) => Text(String(s), { font, weight, color: ink, lineLimit: 1, ...o });
  return { ground, well, ink, gray, accent, muted, t, second: (s, font = 15, o = {}) => t(s, font, "regular", { color: gray, ...o }),
    round: (icon, label, action, args, o) => Button({ action, args, hidden: o?.hidden }, Icon(icon, { label, font: 17, color: gray, width: 32, height: 32, ...o, hidden: undefined })),
    root: { containerBackground: { linear: [ground, ground] }, tint: accent, color: ink, lineGap: 3, padding: 4, ...FULL } }; };
const { ground, well, ink, gray, accent, t, second, round, root: base } = system({ ground: "#121620", well: "#1B2130", ink: "#EDF1F7", gray: "#EDF1F7B3", accent: "#2FB8A6", muted: "#EDF1F78C" });

const dayVN = ms => Math.floor((ms + VN) / 86400000);
const hm = s => String(s).slice(0, 5);                                     // "03:00 31/12" → "03:00"
const vnOf = (e, now) => (dayVN(e.a) === dayVN(now) ? hm(e.vn) : e.vn);  // hôm nay chỉ giờ, ngày khác kèm ngày
const both = (e, now) => vnOf(e, now) + " VN · " + e.u + " UTC";
// Badge server: cùng bề rộng ở mọi dòng để cột chữ thẳng hàng
const chip = (e, font = 13) => t(e.c, font, "bold", { color: "#101521", background: BADGE[e.k] ?? "#8A93A6", cornerRadius: 6, width: font === 13 ? 38 : 48, height: font + 7, minScale: 0.7 });
// Đồng hồ tự chạy: tới giờ bắt đầu, hoặc tới giờ kết thúc khi đang diễn ra
const tick = (e, now, font, o = {}) => Text({ date: e.a > now ? e.a : e.b, style: "timer" }, { font, weight: "bold", monospacedDigit: true, color: ink, lineLimit: 1, fixedSize: true, ...o });
const plusOf = (list, e) => list.filter(x => x.a === e.a).length - 1;

widget = {
  layout: 2,
  settings: {
    option: { title: "Server", type: "list", choices: SERVERS, default: "Tất cả", reload: true },
  },
  perSettings: ["items", "on", "at"],
  initialState: { items: [], on: null, at: 0 },
  refreshMinutes: EVERY,
  leftOut: { small: ["refresh"], medium: ["refresh"] },
  async load(ctx) {
    const pick = settingsOf(ctx).option, code = pick && pick !== SERVERS[0] ? String(pick).split(" ")[0] : "";
    const r = await fetch(FEED + (code ? "?s=" + encodeURIComponent(code) : ""));
    if (!r.ok) throw new Error("HTTP " + r.status + " for widget feed: " + (await r.text()).slice(0, 200));
    const j = await r.json();
    if (!j || typeof j.enabled !== "boolean" || !Array.isArray(j.items)) throw new Error("widget feed gave another shape");
    ctx.state.on = j.enabled;
    ctx.state.items = j.items.filter(i => i && typeof i.startUtc === "number").slice(0, 40).map(i => ({
      c: String(i.code ?? "?").slice(0, 4), n: String(i.name ?? ""), k: String(i.color ?? ""), t: String(i.title ?? ""),
      a: i.startUtc, b: Math.max(Number(i.endUtc) || 0, i.startUtc), m: !!i.major, vn: String(i.vn ?? ""), u: String(i.utc ?? "") }));
    ctx.state.at = ctx.now;
  },
  timeline(ctx) {
    // Mỗi lần một sự kiện bắt đầu hay kết thúc, ô chính tự chuyển sang mốc kế tiếp, kể cả khi mất mạng
    const at = ctx.state.items.flatMap(e => [e.a, e.b]).filter(x => x > ctx.now);
    return [...new Set(at)].sort((x, y) => x - y).slice(0, 40).map(x => ({ at: x + 1000, state: {} }));
  },
  relevantNow(ctx) { const e = ctx.state.items.find(x => x.b > ctx.now); return !!e && e.a - ctx.now <= 15 * MIN; },
  actions: { async refresh(ctx) { await widget.load(ctx); } },
  lockScreen: {
    circular: ctx => { const e = ctx.state.items.find(x => x.b > ctx.now);
      return VStack({ spacing: 0 }, Text(e ? e.c : "Lịch", { font: 13, weight: "semibold", lineLimit: 1 }), Text(e ? hm(e.vn) : "–", { font: 17, weight: "bold", lineLimit: 1, minScale: 0.6 })); },
    rectangular: ctx => { const e = ctx.state.items.find(x => x.b > ctx.now);
      if (!e) return VStack({ align: "leading", spacing: 0, ...LEFT }, Text("Lịch Kingdom", { font: 15, weight: "semibold" }), Text(ctx.state.on === false ? "Chưa chia sẻ" : "Không có sự kiện", { font: 15, color: "secondary", lineLimit: 1 }));
      return VStack({ align: "leading", spacing: 0, ...LEFT },
        Text(e.t, { font: 15, weight: "semibold", lineLimit: 2, minScale: 0.6 }),
        HStack({ spacing: 4 }, Text(e.a > ctx.now ? e.c + " " + hm(e.vn) + " VN" : e.c + " · còn", { font: 15, color: "secondary", lineLimit: 1, fixedSize: true }), Text({ date: e.a > ctx.now ? e.a : e.b, style: "timer" }, { font: 15, monospacedDigit: true, lineLimit: 1 }))); },
    inline: ctx => { const e = ctx.state.items.find(x => x.b > ctx.now);
      return e ? HStack(Text(e.c + " " + hm(e.vn) + " · "), Text({ date: e.a > ctx.now ? e.a : e.b, style: "timer" })) : Text("Lịch Kingdom"); },
  },
  extraWide: ctx => widget.render(ctx),
  render(ctx) {
    const f = ctx.family, s = ctx.state, now = ctx.now;
    const ahead = s.items.filter(e => e.b > now), hero = ahead[0];
    const again = () => round("arrow-clockwise", "Tải lại", "refresh", {}, { frameAlign: "trailing" });
    if (!hero) {
      const [big, note, icon] = !s.at ? ["Đang tải", "Lịch Kingdom", "calendar"] : s.on === false ? ["Chưa chia sẻ", "Lịch Kingdom", "lock"] : ["Không có sự kiện", "48 giờ tới", "calendar-check"];
      return VStack({ ...base, align: "leading", spacing: 4 },
        HStack({ align: "top", maxWidth: "infinity" }, Icon(icon, { font: 20, color: accent, width: 36, height: 36, background: well, cornerRadius: 12 }), Spacer(), f === "small" ? null : again()),
        Spacer(), second(note, 15), t(big, f === "small" ? 17 : 28, "bold", { minScale: 0.8 }));
    }
    const live = e => e.a <= now;
    const plus = plusOf(ahead, hero), plusText = plus > 0 ? "+" + plus + " cùng giờ" : "";
    const star = e => (e.m ? Icon("star", { font: 17, style: "fill", color: accent, label: "Mốc lớn" }) : null);

    // SMALL: mốc kế tiếp, đồng hồ tự chạy, giờ VN và UTC
    if (f === "small") {
      return VStack({ ...base, align: "leading", spacing: 4 },
        HStack({ spacing: 6 }, chip(hero), t(hm(hero.vn) + " VN", 13, "regular")),
        t(hero.t, 13, "semibold", { lineLimit: 3, lineGap: 0, maxHeight: "infinity", frameAlign: "topLeading" }),
        tick(hero, now, 20),
        second(live(hero) ? "Đang diễn ra" : hero.u + " UTC" + (plus > 0 ? " · +" + plus : ""), 13, { label: plus > 0 && !live(hero) ? hero.u + " UTC, " + plusText : undefined }));
    }

    // Dòng của danh sách: badge, tên sự kiện 2 dòng, cột giờ VN trên giờ UTC ở cuối dòng
    // Ngày khác (giờ VN) thì thay chữ "VN" bằng thứ: "T6 07:00"
    const WD = ["CN", "T2", "T3", "T4", "T5", "T6", "T7"];
    const when = e => VStack({ align: "trailing", spacing: 4, fixedSize: true },
      t(live(e) ? "Đang mở" : dayVN(e.a) === dayVN(now) ? hm(e.vn) + " VN" : WD[new Date(e.a + VN).getUTCDay()] + " " + hm(e.vn), 13, "semibold"),
      second(live(e) ? "tới " + new Date(e.b + VN).toISOString().slice(11, 16) : e.u + " UTC", 13));
    // Dòng cao từ 54 (large trở lên) cho tên 3 dòng: tên dài xuống dòng thay vì bị cắt
    const row = (e, pitch) => HStack({ spacing: 8, height: pitch, align: "center", ...LEFT },
      chip(e), t(e.t, 13, "semibold", { lineLimit: pitch >= 50 ? 3 : 2, lineGap: 0, ...LEFT }), star(e), when(e));

    // MEDIUM: dòng tiêu đề là đồng hồ tới mốc kế tiếp (+N cùng giờ), rồi danh sách có trang từ mốc kế tiếp
    if (f === "medium") {
      const pitch = Math.floor((ctx.height - 40 - 32) / 2);
      return List({ ...base, id: "ev", spacing: 0 },
        Header({ height: 32 }, HStack({ spacing: 8, maxWidth: "infinity", frameAlign: "leading" },
          plusText ? null : second("Còn", 15, { fixedSize: true }), tick(hero, now, 17), plusText ? t(plusText, 13, "semibold", { color: accent, fixedSize: true }) : null)),
        ahead.map(e => row(e, pitch)));
    }

    // LARGE / EXTRA LARGE / EXTRA WIDE: mốc kế tiếp ở trên (cao cố định), danh sách có trang bên dưới
    const HERO = 110;
    const heroBlock = VStack({ align: "leading", spacing: 4, height: HERO, ...LEFT },
      HStack({ spacing: 8, align: "top", ...LEFT }, chip(hero, 15), t(hero.t, 17, "semibold", { lineLimit: 2, lineGap: 0, ...LEFT }), star(hero)),
      HStack({ spacing: 12, align: "center", ...LEFT }, live(hero) ? second("còn", 15) : null, tick(hero, now, 28), Spacer({ minLength: 0 }),
        plusText ? t(plusText, 15, "semibold", { color: accent, fixedSize: true }) : null),
      second((live(hero) ? "Đang diễn ra · " : "") + both(hero, now), 15),
      Spacer({ minLength: 0 }));
    const rest = ahead.slice(1);
    const listOf = room => {
      const n = Math.max(1, Math.floor((room - 32) / 53)), pitch = Math.floor((room - 32) / n);
      return rest.length ? ZStack({ align: "topTrailing", ...FULL },
        List({ id: "ev", spacing: 0 }, Header({ height: 32, padding: { trailing: 32 } }, t(rest.length + " sự kiện tới", 17, "semibold", { minScale: 0.8, maxWidth: "infinity", frameAlign: "leading" })),
          rest.map(e => row(e, pitch))), HStack({ height: 32 }, again()))
        : VStack({ ...FULL, align: "leading", spacing: 4 }, HStack({ height: 32, maxWidth: "infinity" }, second("Không còn sự kiện khác", 13), Spacer(), again()), Spacer());
    };
    const stale = ctx.loadError && now - s.at > 2 * EVERY * MIN ? HStack({ spacing: 4 }, second("Cập nhật", 13), Text({ date: s.at, style: "relative" }, { font: 13, color: gray, lineLimit: 1 })) : null;
    // Khối mới của extraLarge / extraWide: số sự kiện 48 giờ tới theo server
    const COUNTS = 41;
    const counts = () => { const by = new Map(); for (const e of ahead) by.set(e.c, { e, n: (by.get(e.c)?.n ?? 0) + 1 });
      return VStack({ align: "leading", spacing: 6, height: COUNTS, ...LEFT }, second("48 giờ tới theo server", 13),
        HStack({ spacing: 12 }, [...by.values()].slice(0, 5).map(({ e, n }) => HStack({ spacing: 4 }, t(e.c, 13, "bold", { color: BADGE[e.k] ?? gray }), t(n, 13, "semibold", { monospacedDigit: true, fixedSize: true }))))); };
    if (f === "extraWide") {
      return HStack({ ...base, spacing: 32, align: "top" },
        VStack({ align: "leading", spacing: 16, maxWidth: "infinity", maxHeight: "infinity" }, heroBlock, Spacer({ minLength: 0 }), stale, counts()),
        VStack({ maxWidth: "infinity", maxHeight: "infinity" }, listOf(ctx.height - 40)));
    }
    const xl = f === "extraLarge", room = ctx.height - 40 - HERO - 16 - (xl ? COUNTS + 16 : 0);
    return VStack({ ...base, align: "leading", spacing: 16 }, heroBlock, xl ? counts() : null, stale, listOf(room));
  },
};
