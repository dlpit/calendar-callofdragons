"""Test feed widget công khai trên Worker local: python3 test/widget_integration.py <base_url> <admin_secret>.
Chạy trên DB mới (run-local.sh). Kiểm: mặc định tắt (vẫn 200), chỉ server đã mở, ?s= chuẩn hóa, cache, không lộ ghi chú/tick/mã,
phân quyền /admin/widget, và feed không làm đổi hành vi đồng bộ."""
import json, sys, time, uuid, urllib.request, urllib.error

BASE, SECRET = sys.argv[1], sys.argv[2]
MIN, HOUR, DAY = 60_000, 3_600_000, 86_400_000

def call(method, path, body=None, secret=SECRET, raw=False):
    h = {'content-type': 'application/json'}
    if secret is not None: h['authorization'] = f'Bearer {secret}'
    req = urllib.request.Request(BASE + path, method=method, data=json.dumps(body).encode() if body is not None else None, headers=h)
    try:
        with urllib.request.urlopen(req) as r:
            data = r.read()
            return (r.status, json.loads(data), dict(r.headers)) if raw else (r.status, json.loads(data))
    except urllib.error.HTTPError as e:
        data = e.read()
        return (e.code, json.loads(data), dict(e.headers)) if raw else (e.code, json.loads(data))

def feed(q='', **kw):
    return call('GET', '/widget/upcoming' + q, secret=None, **kw)

def check(cond, msg):
    print(('OK   ' if cond else 'FAIL ') + msg)
    if not cond: sys.exit(1)

now = int(time.time() * 1000)
s_vie, s_rff, s_otf = (str(uuid.uuid4()) for _ in range(3))
def server(u, code, name, color, order):
    return dict(uuid=u, code=code, name=name, color=color, utc_offset_min=0, sort_order=order, notify_discord=False,
                discord_role_id=None, updated_at=now, deleted_at=None)
def event(sid, title, start, **kw):
    e = dict(uuid=str(uuid.uuid4()), server_uuid=sid, title=title, start_utc=start, duration_min=0, recurrence=None, until_utc=None,
             remind_offsets=[5], sound=True, is_major=False, notify_telegram=True, notify_discord=None, updated_at=now, deleted_at=None)
    e.update(kw); return e

# Mốc giờ tròn để kiểm nhãn: giờ UTC kế tiếp + 2h
t0 = (now // HOUR + 2) * HOUR
e_a = event(s_vie, 'Dark Fort', t0, is_major=True)
e_b = event(s_vie, 'Dragon raid', t0)                       # trùng giờ với Dark Fort
e_c = event(s_rff, 'Reset ngày', (now // DAY + 1) * DAY, recurrence={'kind': 'daily', 'every': 1})
e_d = event(s_otf, 'Caravan OTF', t0 + HOUR)                # server chưa mở
e_old = event(s_vie, 'Đã qua', now - 3 * HOUR)
e_live = event(s_vie, 'Đang diễn ra', now - 10 * MIN, duration_min=60)
e_far = event(s_vie, 'Xa quá', now + 5 * DAY)
st, _ = call('POST', '/sync/push', {
    'servers': [server(s_vie, 'VIE', '991', 's2', 1), server(s_rff, 'RFF', '283', 's1', 2), server(s_otf, 'OTF', '977', 's3', 3)],
    'events': [e_a, e_b, e_c, e_d, e_old, e_live, e_far],
    'notes': [dict(uuid=str(uuid.uuid4()), server_uuid=None, event_uuid=e_a['uuid'], body='Tọa độ bí mật X 512 Y 803', updated_at=now, deleted_at=None)],
    'states': [dict(event_uuid=e_b['uuid'], occ_utc=t0, done_at=now, skipped=False, snooze_until=None, updated_at=now)],
})
check(st == 200, 'push dữ liệu mẫu')

# 1. Mặc định tắt: 200 (iPhone từ chối widget nếu nhận 4xx), không có gì
st, f, h = feed(raw=True)
check(st == 200 and f['enabled'] is False and f['items'] == [] and f['servers'] == [], 'mặc định tắt: 200, enabled=false, rỗng')
check('public' in h.get('Cache-Control', h.get('cache-control', '')), 'feed có Cache-Control public')
st, f = feed('?s=vie')
check(st == 200 and f['enabled'] is False, 'tắt + ?s= vẫn 200')

# 2. Phân quyền /admin/widget
check(call('GET', '/admin/widget', secret=None)[0] == 401, '/admin/widget không token: 401')
check(call('GET', '/admin/widget', secret='sai')[0] == 401, '/admin/widget token sai: 401')
st, v = call('POST', '/admin/viewer-tokens', {'label': 'w', 'allowed_server_ids': None})
vt = v['token']
check(call('GET', '/admin/widget', secret=vt)[0] == 403, 'Chỉ xem: GET /admin/widget 403')
check(call('POST', '/admin/widget', {'enabled': True}, secret=vt)[0] == 403, 'Chỉ xem: POST /admin/widget 403')
check(call('POST', '/admin/widget', {'enabled': 'yes'})[0] == 400, 'enabled sai kiểu: 400')
check(call('POST', '/admin/widget', {'servers': ['KHONG']})[0] == 400, 'server không có: 400')
st, w = call('GET', '/admin/widget')
check(st == 200 and w['enabled'] is False and w['notes'] is False and len(w['servers']) == 3 and not any(s['published'] for s in w['servers']),
      'Quản trị xem cấu hình: tắt, ghi chú tắt, chưa mở server nào')

# 3. Bật cho VIE + RFF ("mã tên" và chữ thường đều nhận)
st, w = call('POST', '/admin/widget', {'enabled': True, 'servers': ['vie 991', 'RFF']})
check(st == 200 and w['enabled'] and [s['code'] for s in w['servers'] if s['published']] == ['VIE', 'RFF'], 'bật VIE + RFF')
time.sleep(0.5)
st, f, h = feed(raw=True)
titles = [i['title'] for i in f['items']]
check(st == 200 and f['enabled'] and [s['code'] for s in f['servers']] == ['VIE', 'RFF'], 'feed chỉ liệt kê server đã mở')
check('Caravan OTF' not in titles and 'OTF' not in json.dumps(f), 'server chưa mở không lộ')
check('Đã qua' not in titles and 'Xa quá' not in titles, 'bỏ việc đã qua và ngoài 48 giờ')
check('Đang diễn ra' in titles, 'giữ việc đang diễn ra (có thời lượng)')
same = [i for i in f['items'] if i['startUtc'] == t0]
check([i['title'] for i in same] == ['Dark Fort', 'Dragon raid'] and same[0]['major'] is True, 'hai việc trùng giờ đứng cạnh nhau, giữ mốc lớn')
check(f['items'] == sorted(f['items'], key=lambda i: i['startUtc']), 'sắp theo giờ bắt đầu')
vn = time.strftime('%H:%M %d/%m', time.gmtime((t0 + 7 * HOUR) / 1000)); utc = time.strftime('%H:%M', time.gmtime(t0 / 1000))
check(same[0]['vn'] == vn and same[0]['utc'] == utc, f'nhãn giờ VN {vn} và UTC {utc}')
check(sum(1 for i in f['items'] if i['title'] == 'Reset ngày') >= 1, 'lặp hằng ngày được tính sẵn')
raw = json.dumps(f, ensure_ascii=False)
for bad in ['Tọa độ', 'note', 'done', 'snooze', 'uuid', 'ccv_', SECRET, 'notify', 'remind', 'role']:
    check(bad not in raw, f'feed không có "{bad}"')
check(set(f['items'][0]) == {'code', 'name', 'color', 'title', 'startUtc', 'endUtc', 'major', 'vn', 'utc'}, 'đúng bộ trường')
check(len(raw.encode()) < 16_000, f'feed nhỏ ({len(raw.encode())} byte)')

# 4. ?s= chuẩn hóa: chữ thường, khoảng trắng, "mã tên" → cùng khóa; mã chưa mở / lạ → rỗng, 200
for q in ['?s=VIE', '?s=%20vie%20', '?s=vie%20991', '?s=Vie']:
    st, g = feed(q)
    check(st == 200 and g['filter'] == 'VIE' and g['items'] and all(i['code'] == 'VIE' for i in g['items']), f'{q} → VIE')
for q in ['?s=OTF', '?s=zzzz', '?s=%3Cscript%3E', '?s=' + 'A' * 300]:
    st, g = feed(q)
    check(st == 200 and g['items'] == [] and g['enabled'], f'{q[:20]} → rỗng, 200')
check(feed('?s=')[1]['filter'] is None and feed('?s=all')[1]['filter'] is None, '?s= rỗng / all → mọi server đã mở')

# 5. Cache: lần 2 trả bản trong cache (dữ liệu mới chưa hiện), POST /admin/widget xóa cache
call('POST', '/sync/push', {'events': [event(s_vie, 'Mới thêm', t0 + 2 * HOUR)]})
check('Mới thêm' not in [i['title'] for i in feed()[1]['items']], 'trong 60 giây: trả bản cache')
call('POST', '/admin/widget', {'notes': True})
time.sleep(0.5)
g = feed()[1]
check('Mới thêm' in [i['title'] for i in g['items']], 'đổi cấu hình: bỏ cache')
check(next(i for i in g['items'] if i['title'] == 'Dark Fort').get('note') == 'Tọa độ bí mật X 512 Y 803', 'bật widget.notes: có ghi chú ngắn')
call('POST', '/admin/widget', {'notes': False})
time.sleep(0.5)
check('Tọa độ' not in json.dumps(feed()[1], ensure_ascii=False), 'tắt widget.notes: ghi chú biến mất')

# 6. Feed bỏ qua header Authorization (kể cả mã Quản trị): luôn là dữ liệu công khai, không hơn
st, g = call('GET', '/widget/upcoming', secret=SECRET)
check(st == 200 and 'Caravan OTF' not in json.dumps(g, ensure_ascii=False), 'gửi kèm mã Quản trị cũng không thấy server chưa mở')
check(call('POST', '/widget/upcoming', {}, secret=None)[0] == 405, 'POST /widget/upcoming: 405')

# 7. Tắt khẩn cấp
call('POST', '/admin/widget', {'enabled': False})
time.sleep(0.5)
st, g = feed()
check(st == 200 and g['enabled'] is False and g['items'] == [], 'tắt: 200, rỗng ngay (cache đã xóa)')

# 8. Không ảnh hưởng phân quyền cũ
check(call('GET', '/sync/pull?since=0', secret=None)[0] == 401, '/sync/pull không token vẫn 401')
check(call('GET', '/sync/pull?since=0', secret=vt)[0] == 200, 'Chỉ xem vẫn pull được')
check(call('POST', '/sync/push', {'events': []}, secret=vt)[0] == 403, 'Chỉ xem vẫn bị chặn push')
st, s = call('GET', '/status')
check(st == 200 and s['widget'] == {'enabled': False, 'servers': 2, 'notes': False}, f'status có widget: {s["widget"]}')
print('ALL OK')
