// Lịch Kingdom: sự kiện Call of Dragons sắp tới từ feed công khai của Calendar Callofdragons (Cloudflare Worker).
// Giờ game là UTC+0; giờ VN = UTC + 7. Feed chỉ đọc, không mã: Quản trị bật/tắt và chọn server bằng WIDGET.bat trên PC.
const M = Modifier, P = ColorProvider, { Normal, SemiBold, Bold } = FontWeight, middle = Alignment.CenterVertically;
const FEED = "https://calendar-callofdragons.example.workers.dev/widget/upcoming";
const SERVERS = ["Tất cả", "RFF 283", "VIE 991", "OTF 977", "GT 150", "VFF 1093"];
const settingsOf = ctx => ctx.settings ?? Object.fromEntries(Object.entries(widget.settings).map(([k, s]) => [k, s.default]));
const MIN = 60000, VN = 7 * 3600000, EVERY = 30;
// Nền tối như widget PC; badge màu server giống --s1 … --s8, chữ trên badge luôn tối
const K = { ground: P("#121620", "#0E1119"), ink: P("#EDF1F7", "#EDF1F7"), soft: P("#B9C0CD", "#AEB5C2"), muted: P("#9AA2B1", "#8E96A5"), box: P("#1B2130", "#181D2A"), accent: P("#2FB8A6", "#2FB8A6"), onAccent: P("#101521", "#101521"), track: P("#2A3142", "#262C3B"), line: P("#3A4256", "#353C4F") };
const BADGE = { s1: "#F2B33D", s2: "#2FB8A6", s3: "#F0605D", s4: "#5B9BFF", s5: "#A88BFA", s6: "#8BC34A", s7: "#F27BB5", s8: "#5CC8E8" };

// SYSTEM, from start.js, as it is
const edge = ctx => (ctx.width < 150 || ctx.height < 130 ? 16 : 20);
const say = (text, size, weight, color, m = M, more) => Text(String(text), m, { fontSize: size, fontWeight: weight, color, letterSpacing: 0, maxLines: 1, overflow: TextOverflow.Ellipsis, ...(more?.maxLines > 1 && size < 20 ? { lineHeight: size * 1.3 } : {}), ...more });
const tag = (K, text, width, lit = true, size = 15) => Box(M.width(width).heightIn({ min: size > 13 ? 36 : 30 }).background(lit ? K.accent : K.box, RoundedCornerShape(10)), { contentAlignment: Alignment.Center }, say(text, size, FontWeight.Bold, lit ? K.onAccent : K.ink));   // 1 width for all rows, x ctx.fontScale
const fits = (room, pitch, ctx) => Math.max(1, Math.floor(room / (pitch * Math.min(ctx.fontScale, 1.2)) + (ctx.fontScale > 1 ? 0.15 : 0)));

const dayVN = ms => Math.floor((ms + VN) / 86400000);
const hm = s => String(s).slice(0, 5);                                       // "03:00 31/12" → "03:00"
const WD = ["CN", "T2", "T3", "T4", "T5", "T6", "T7"];
const vnShort = (e, now) => (dayVN(e.a) === dayVN(now) ? hm(e.vn) + " VN" : WD[new Date(e.a + VN).getUTCDay()] + " " + hm(e.vn));
const both = (e, now) => (dayVN(e.a) === dayVN(now) ? hm(e.vn) : e.vn) + " VN · " + e.u + " UTC";
const chip = (ctx, e, size = 13) => Box(M.width((size > 13 ? 46 : 40) * ctx.fontScale).heightIn({ min: size + 9 }).background(BADGE[e.k] ?? "#8A93A6", RoundedCornerShape(6)), { contentAlignment: Alignment.Center },
  say(e.c, size, Bold, "#101521", M, { textAlign: TextAlign.Center }));
// Đồng hồ đếm ngược tự chạy tới giờ bắt đầu (hoặc tới giờ kết thúc khi đang diễn ra)
const clock = (e, now, size) => Chronometer({ base: e.a > now ? e.a : e.b, countDown: true, color: K.ink, fontSize: size, fontWeight: Bold });

widget = {
  settings: {
    server: { title: "Server", type: "list", choices: SERVERS, default: "Tất cả", reload: true },
  },
  perSettings: ["items", "on", "at"],
  initialState: { items: [], on: null, at: 0 },
  refreshMinutes: EVERY,
  leftOut: { small: ["refresh"] },
  async load(ctx) {
    const pick = settingsOf(ctx).server, code = pick && pick !== SERVERS[0] ? String(pick).split(" ")[0] : "";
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
    // Mỗi lần một sự kiện bắt đầu hay kết thúc, mốc kế tiếp tự chuyển, kể cả khi mất mạng
    const at = ctx.state.items.flatMap(e => [e.a, e.b]).filter(x => x > ctx.now);
    return [...new Set(at)].sort((x, y) => x - y).slice(0, 40).map(x => ({ at: x + 1000, state: {} }));
  },
  actions: { async refresh(ctx) { await widget.load(ctx); } },
  lockScreen: {
    circular: ctx => { const e = ctx.state.items.find(x => x.b > ctx.now);
      const fs = ctx.width < 64 ? 11 : 13;
      return Column(M.fillMaxSize().padding(10).semantics({ contentDescription: e ? "Lịch Kingdom, " + e.c + " " + hm(e.vn) + " giờ VN" : "Lịch Kingdom" }), { horizontalAlignment: Alignment.CenterHorizontally, verticalArrangement: Arrangement.Center },
        Text(e ? e.c : "Lịch", { fontSize: fs, fontWeight: SemiBold, color: Color.White, maxLines: 1 }), Text(e ? hm(e.vn) : "–", { fontSize: fs, fontWeight: Bold, color: Color.White, maxLines: 1 })); },
    rectangular: ctx => { const e = ctx.state.items.find(x => x.b > ctx.now), narrow = ctx.width < 150;
      return Column(M.fillMaxSize().padding({ start: 20, end: 16, vertical: 6 }), { verticalArrangement: Arrangement.Center },
        Text(e ? (narrow ? "" : e.c + " ") + hm(e.vn) + " VN" : narrow ? "Lịch" : "Lịch Kingdom", { fontSize: narrow ? 15 : 12, fontWeight: narrow ? Bold : Normal, color: Color.White, maxLines: 1 }),
        Text(e ? (narrow ? e.u + " UTC" : e.t) : ctx.state.on === false ? "Chưa chia sẻ" : narrow ? "Trống" : "Không có sự kiện", { fontSize: 12, lineHeight: 14, fontWeight: narrow ? Normal : Bold, color: Color.White, maxLines: narrow ? 1 : 3, overflow: TextOverflow.Ellipsis })); },
  },
  render(ctx) {
    const W = ctx.width, H = ctx.height, f = ctx.size, E = edge(ctx), s = ctx.state, now = ctx.now;
    const ahead = s.items.filter(e => e.b > now), hero = ahead[0];
    const root = content => Surface({ color: K.ground, contentColor: K.ink }, content);
    const again = IconButton(M.size(20).requiredSize(32), { onClick: action("refresh") }, Icon("arrowClockwise", { tint: K.soft, contentDescription: "Tải lại" }));
    if (!hero) {
      const [big, note] = !s.at ? ["Đang tải", "Lịch Kingdom"] : s.on === false ? ["Chưa chia sẻ", "Lịch Kingdom"] : ["Không có sự kiện", "48 giờ tới"];
      return root(Column(M.fillMaxSize().padding(E),
        Row(M.fillMaxWidth(), { verticalAlignment: middle }, Box(M.size(36).background(K.box, RoundedCornerShape(12)), { contentAlignment: Alignment.Center }, Icon(s.on === false ? "lock" : "calendar", M.size(20), { tint: K.accent })), Spacer(M.weight(1)), f === "small" ? null : again),
        Spacer(M.weight(1)), say(note, 15, Normal, K.soft), say(big, W - 2 * E < 200 ? 17 : 28, Bold, K.ink, M, { maxLines: 2 })));
    }
    const live = e => e.a <= now;
    const plus = ahead.filter(x => x.a === hero.a).length - 1, plusText = plus > 0 ? "+" + plus + " cùng giờ" : "";
    // Ô mốc kế tiếp: badge + tên, "Còn" + đồng hồ, giờ VN · UTC, nhãn "+N cùng giờ"
    const head = (m, w, small) => Column(m, { verticalArrangement: Arrangement.spacedBy(small ? 4 : 6) },
      Row(M.fillMaxWidth(), { verticalAlignment: middle, horizontalArrangement: Arrangement.spacedBy(8) }, chip(ctx, hero, small ? 13 : 15),
        say(small ? hm(hero.vn) + (w >= 118 * ctx.fontScale ? " VN" : "") : hero.n, small ? 13 : 15, small ? SemiBold : Normal, small ? K.ink : K.soft, M.weight(1)),
        !small && plusText ? say(plusText, 15, SemiBold, K.accent) : null),
      say(hero.t, small ? 13 : 17, SemiBold, K.ink, M, { maxLines: small ? (plusText ? 2 : 3) : 2 }),
      Row({ verticalAlignment: Alignment.Bottom, horizontalArrangement: Arrangement.spacedBy(6) }, say("Còn", small ? 13 : 15, Normal, K.soft, M.padding({ bottom: 4 })), clock(hero, now, small ? (w < 112 * ctx.fontScale ? 17 : 20) : w >= 300 ? 34 : 28)),
      say(small ? hero.u + " UTC" : (live(hero) ? "Đang diễn ra · " : "") + both(hero, now), small ? 13 : 15, Normal, K.soft, M, { maxLines: 2 }),
      small && plusText ? say(plusText, 13, SemiBold, K.accent) : null);
    // Dòng danh sách: thẻ giờ VN (thẻ của khung kế tiếp sáng màu nhấn), tên 2 dòng, mã server màu + giờ UTC
    const TW = 68 * ctx.fontScale, timeOf = e => (live(e) ? "Đang mở" : dayVN(e.a) === dayVN(now) ? hm(e.vn) : WD[new Date(e.a + VN).getUTCDay()] + " " + hm(e.vn));
    const code = e => Row({ horizontalArrangement: Arrangement.spacedBy(6) }, say(e.c, 13, Bold, BADGE[e.k] ?? K.soft), say(e.u + " UTC", 13, Normal, K.soft), e.m ? Icon("starFilled", M.size(16), { tint: K.accent, contentDescription: "Mốc lớn" }) : null);
    const row = (k, rw) => e => rw >= 220
      ? Row(M.fillMaxWidth().fillParentMaxHeight(1 / k), { verticalAlignment: middle, horizontalArrangement: Arrangement.spacedBy(10) },
          tag(K, timeOf(e), TW, e.a === hero.a, 13), Column(M.weight(1), { verticalArrangement: Arrangement.spacedBy(4) }, say(e.t, 13, SemiBold, K.ink, M, { maxLines: 2 }), code(e)))
      // Cột hẹp: mã server màu + giờ VN, rồi tên (giờ UTC ở ô mốc kế tiếp)
      : Column(M.fillMaxWidth().fillParentMaxHeight(1 / k), { verticalArrangement: Arrangement.spacedBy(4) },
          Row({ horizontalArrangement: Arrangement.spacedBy(6) }, say(e.c, 13, Bold, BADGE[e.k] ?? K.soft), say(timeOf(e), 13, SemiBold, e.a === hero.a ? K.accent : K.ink)),
          say(e.t, 13, SemiBold, K.ink, M, { maxLines: rw < 160 ? 3 : 2 }));
    const list = (m, items, rw, rh) => { const k = fits(rh, rw >= 220 ? 56 : rw < 160 ? 72 : 56, ctx);
      return LazyColumn(m, itemsIndexed(items, { key: (i, e) => e.c + e.a + e.t }, (i, e) => row(k, rw)(e))); };
    const title = (n, withRefresh, rw) => Row(M.fillMaxWidth().heightIn({ min: 32 }), { verticalAlignment: middle }, say(rw < 160 ? "Sắp tới" : n + " sự kiện tới", 15, SemiBold, K.ink, M.weight(1)), withRefresh ? again : null);
    const rest = ahead.slice(1);

    // SMALL: cuộn được: mốc kế tiếp chiếm cả ô, kéo xuống xem các mốc sau
    if (f === "small" || (f === "wide" && W < 330 && H >= 160)) {
      return root(LazyColumn(M.fillMaxSize().padding({ horizontal: E, top: E, bottom: 8 }),
        item({ key: "hero" }, Box(M.fillMaxWidth().fillParentMaxHeight(1), head(M.fillMaxWidth(), W - 2 * E, true))),
        items(rest, { key: e => e.c + e.a + e.t }, e => Column(M.fillMaxWidth().fillParentMaxHeight(1).padding({ top: 4 }), { verticalArrangement: Arrangement.spacedBy(4) },
          tag(K, timeOf(e), TW, e.a === hero.a, 13), say(e.t, 13, SemiBold, K.ink, M, { maxLines: 3 }),
          Row({ verticalAlignment: middle, horizontalArrangement: Arrangement.spacedBy(6) }, say(e.c, 13, Bold, BADGE[e.k] ?? K.soft), e.m ? Icon("starFilled", M.size(16), { tint: K.accent, contentDescription: "Mốc lớn" }) : null),
          say(e.u + " UTC", 13, Normal, K.soft)))));
    }
    // WIDE: mốc kế tiếp bên trái, danh sách bên phải; thấp dưới 160 thì chỉ còn mốc kế tiếp
    if (f === "wide") {
      const lw = Math.round(W * 0.44), rw = W - lw - E - 12;
      if (H < 160) return root(Row(M.fillMaxSize().padding({ horizontal: E, vertical: 12 }), { verticalAlignment: middle, horizontalArrangement: Arrangement.spacedBy(12) },
        Column(M.weight(1), { verticalArrangement: Arrangement.spacedBy(4) }, Row({ verticalAlignment: middle, horizontalArrangement: Arrangement.spacedBy(8) }, chip(ctx, hero), say(hm(hero.vn) + " VN", 13, SemiBold, K.ink)),
          say(hero.t, 13, SemiBold, K.ink, M, { maxLines: 2 })),
        Column({ horizontalAlignment: Alignment.End, verticalArrangement: Arrangement.spacedBy(2) }, say(plusText || "Còn", 13, plusText ? SemiBold : Normal, plusText ? K.accent : K.soft), clock(hero, now, 20), say(hero.u + " UTC", 13, Normal, K.soft))));
      if (rw < 220) return root(Row(M.fillMaxSize().padding(E), { horizontalArrangement: Arrangement.spacedBy(12) }, head(M.width(lw - E), lw - E, true),
        Column(M.weight(1).fillMaxHeight(), title(rest.length, true, rw), list(M.weight(1).fillMaxWidth(), rest, rw, H - 2 * E - 32))));
      return root(Row(M.fillMaxSize().padding(E), { horizontalArrangement: Arrangement.spacedBy(12) },
        head(M.width(lw - E), lw - E, true),
        Column(M.weight(1).fillMaxHeight(), title(rest.length, true, rw), list(M.weight(1).fillMaxWidth(), rest, rw, H - 2 * E - 32))));
    }
    // TALL / LARGE: mốc kế tiếp ở trên, danh sách bên dưới; large từ 480 dp có thêm khối đếm theo server
    const xl = f === "large" && H >= 480;
    const by = new Map(); for (const e of ahead) by.set(e.c, { e, n: (by.get(e.c)?.n ?? 0) + 1 });
    const counts = Column(M.fillMaxWidth().padding({ top: 16 }), { verticalArrangement: Arrangement.spacedBy(6) }, say("48 giờ tới theo server", 13, Normal, K.soft),
      Row({ horizontalArrangement: Arrangement.spacedBy(10) }, [...by.values()].slice(0, Math.max(1, Math.floor((W - 2 * E) / (54 * ctx.fontScale)))).map(({ e, n }) => Row({ horizontalArrangement: Arrangement.spacedBy(4) }, say(e.c, 13, Bold, BADGE[e.k] ?? K.soft), say(n, 13, SemiBold, K.ink, M, { fontFeatureSettings: "tnum" })))));
    const headH = f === "tall" ? 124 : 140;
    return root(Column(M.fillMaxSize().padding(E),
      head(M.fillMaxWidth(), W - 2 * E, f === "tall"), xl ? counts : null, Spacer(M.height(12)),
      title(rest.length, true, W - 2 * E), list(M.weight(1).fillMaxWidth(), rest, W - 2 * E, H - 2 * E - headH - 44 - (xl ? 60 : 0))));
  },
};
