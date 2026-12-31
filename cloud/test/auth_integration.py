"""Test phân quyền Worker chạy local: python3 test/auth_integration.py <base_url> <admin_secret> <old_sync_secret>.
Chạy trên D1 local trống (test/run-local.sh). Kiểm: 401 với mã sai/thu hồi/cũ, 403 khi Viewer ghi,
Viewer chỉ kéo đúng server được phép và không có trường cá nhân của Admin."""
import json, sys, time, uuid, urllib.request, urllib.error

BASE, ADMIN, OLD = sys.argv[1], sys.argv[2], sys.argv[3]
MIN = 60_000
FORBIDDEN_FIELDS = {'done_at', 'snooze_until', 'notify_telegram', 'notify_discord', 'discord_role_id'}

def call(method, path, body=None, token=ADMIN):
    headers = {'content-type': 'application/json'}
    if token is not None: headers['authorization'] = f'Bearer {token}'
    req = urllib.request.Request(BASE + path, method=method, data=json.dumps(body).encode() if body is not None else None, headers=headers)
    try:
        with urllib.request.urlopen(req) as r: return r.status, json.loads(r.read())
    except urllib.error.HTTPError as e: return e.code, json.loads(e.read() or b'{}')

def check(cond, msg):
    print(('OK   ' if cond else 'FAIL ') + msg)
    if not cond: sys.exit(1)

def keys_deep(o):
    if isinstance(o, dict):
        for k, v in o.items():
            yield k
            yield from keys_deep(v)
    elif isinstance(o, list):
        for v in o: yield from keys_deep(v)

ENDPOINTS = [('GET', '/auth/whoami'), ('GET', '/sync/pull?since=0'), ('POST', '/sync/push'), ('GET', '/status'),
             ('POST', '/test/telegram'), ('POST', '/test/discord'), ('GET', '/admin/viewer-tokens'), ('POST', '/admin/viewer-tokens'),
             ('POST', f'/admin/viewer-tokens/{uuid.uuid4()}/revoke'), ('GET', '/admin/notify'), ('POST', '/admin/notify'),
             ('GET', '/admin/widget'), ('POST', '/admin/widget'), ('GET', '/khong-co')]
WRITE_ENDPOINTS = [e for e in ENDPOINTS if e[1] not in ('/auth/whoami', '/sync/pull?since=0')]

# ---- Dữ liệu: 2 server, sự kiện, tick của Admin, ghi chú sự kiện + ghi chú riêng server ----
now = int(time.time() * 1000)
s1, s2, e1, e2, n_ev, n_srv, n_srv2 = (str(uuid.uuid4()) for _ in range(7))
srv = lambda u, code, discord: dict(uuid=u, code=code, name=code, color='s1', utc_offset_min=0, sort_order=1,
                                     notify_discord=discord, discord_role_id='123456789012345678' if discord else None, updated_at=now, deleted_at=None)
ev = lambda u, s, title: dict(uuid=u, server_uuid=s, title=title, start_utc=now + 60 * MIN, duration_min=0, recurrence=None, until_utc=None,
                              remind_offsets=[15], sound=True, is_major=False, notify_telegram=True, notify_discord=True, updated_at=now, deleted_at=None)
st, r = call('POST', '/sync/push', {
    'servers': [srv(s1, 'VIE', True), srv(s2, 'RFF', False)],
    'events': [ev(e1, s1, 'Sự kiện VIE'), ev(e2, s2, 'Sự kiện RFF')],
    'states': [dict(event_uuid=e1, occ_utc=now + 60 * MIN, done_at=now, skipped=False, snooze_until=now + 5 * MIN, updated_at=now)],
    'notes': [dict(uuid=n_ev, server_uuid=None, event_uuid=e1, body='Hướng dẫn kèo VIE', updated_at=now, deleted_at=None),
              dict(uuid=n_srv, server_uuid=s1, event_uuid=None, body='Ghi chú riêng VIE', updated_at=now, deleted_at=None),
              dict(uuid=n_srv2, server_uuid=s2, event_uuid=None, body='Ghi chú riêng RFF', updated_at=now, deleted_at=None)],
})
check(st == 200, f'Admin push dữ liệu mẫu ({st} {r})')

# ---- 401: thiếu mã, mã sai, SYNC_SECRET cũ ----
for name, tok in [('thiếu mã', None), ('mã sai', 'x' * 40), ('SYNC_SECRET cũ', OLD), ('mã ccv_ bịa', 'ccv_' + 'A' * 43)]:
    codes = {call(m, p, {} if m == 'POST' else None, token=tok)[0] for m, p in ENDPOINTS}
    check(codes == {401}, f'{name} → 401 trên mọi endpoint ({codes})')
check(call('GET', '/health', token=None)[0] == 200, '/health vẫn mở')
check(call('GET', '/widget/upcoming', token=None)[0] == 200, '/widget/upcoming mở (công khai, chỉ đọc)')
check(call('GET', '/widget/upcoming', token='sai')[0] == 200, '/widget/upcoming bỏ qua token sai, không tính lỗi xác thực')

# ---- Admin ----
st, w = call('GET', '/auth/whoami')
check(st == 200 and w['role'] == 'admin', 'whoami Admin → role admin')
st, p = call('GET', '/sync/pull?since=0')
check(st == 200 and p['role'] == 'admin' and len(p['servers']) == 2 and len(p['states']) == 1 and p['servers'][0].get('notify_discord') is not None,
      'Admin pull đủ dữ liệu, có trạng thái và trường thông báo')

check(call('POST', '/admin/viewer-tokens', {'label': ''})[0] == 400, 'tạo mã: tên rỗng → 400')
check(call('POST', '/admin/viewer-tokens', {'label': 'x', 'allowed_server_ids': [str(uuid.uuid4())]})[0] == 400, 'tạo mã: server không tồn tại → 400')
st, t1 = call('POST', '/admin/viewer-tokens', {'label': 'Anh em VIE', 'allowed_server_ids': [s1]})
check(st == 200 and t1['token'].startswith('ccv_') and len(t1['token']) >= 40 and t1['allowed_server_ids'] == [s1] and t1['include_server_notes'] is False,
      'tạo mã Chỉ xem cho 1 server, trả token đúng 1 lần')
st, t2 = call('POST', '/admin/viewer-tokens', {'label': 'Laptop phụ', 'allowed_server_ids': None, 'include_server_notes': True})
check(st == 200 and t2['allowed_server_ids'] is None and t2['include_server_notes'] is False, '0.6.0: yêu cầu kèm ghi chú server bị bỏ qua')

st, lst = call('GET', '/admin/viewer-tokens')
raw = json.dumps(lst)
check(st == 200 and {x['label'] for x in lst['tokens']} == {'Anh em VIE', 'Laptop phụ'}, 'danh sách mã đang hoạt động')
check(t1['token'] not in raw and t2['token'] not in raw and 'token_hash' not in raw and '"token"' not in raw, 'GET danh sách không lộ token hay hash')

V1, V2 = t1['token'], t2['token']

# ---- Viewer: whoami + 403 khi ghi ----
st, w = call('GET', '/auth/whoami', token=V1)
check(st == 200 and w['role'] == 'viewer' and w['label'] == 'Anh em VIE' and w['allowedServerIds'] == [s1], 'whoami Viewer → role viewer, label, server được phép')
for m, p in WRITE_ENDPOINTS:
    code = call(m, p, {} if m == 'POST' else None, token=V1)[0]
    check(code == 403, f'Viewer {m} {p} → 403 ({code})')
before_rev = call('GET', '/status')[1]['rev']
call('POST', '/sync/push', {'events': [ev(e1, s1, 'Viewer sửa lén')]}, token=V1)
check(call('GET', '/status')[1]['rev'] == before_rev and call('GET', '/sync/pull?since=0')[1]['events'][0]['title'] != 'Viewer sửa lén',
      'Viewer push không đổi được dữ liệu')

# ---- Viewer pull: lọc server + bỏ trường cá nhân ----
st, p1 = call('GET', '/sync/pull?since=0', token=V1)
check(st == 200 and p1['role'] == 'viewer', 'Viewer pull 200')
check([s['uuid'] for s in p1['servers']] == [s1] and [e['uuid'] for e in p1['events']] == [e1], 'Viewer 1 server chỉ thấy server + sự kiện của server đó')
check(p1['states'] == [], 'Viewer không nhận trạng thái tick/hoãn của Admin')
leaked = FORBIDDEN_FIELDS & set(keys_deep(p1))
check(not leaked, f'Viewer pull không có {sorted(FORBIDDEN_FIELDS)} (lộ: {sorted(leaked)})')
check({n['uuid'] for n in p1['notes']} == {n_ev}, 'Viewer nhận ghi chú gắn sự kiện, không nhận ghi chú riêng server khi mã không cho')
st, p2 = call('GET', '/sync/pull?since=0', token=V2)
check({s['uuid'] for s in p2['servers']} == {s1, s2} and {n['uuid'] for n in p2['notes']} == {n_ev}, 'mã xem mọi server chỉ nhận ghi chú sự kiện, không ghi chú server')

check(not (FORBIDDEN_FIELDS & set(keys_deep(p2))) and p2['states'] == [], 'mã xem mọi server cũng không có trường cá nhân')

# Xóa sự kiện ở máy Admin thì người xem cũng xóa theo
call('POST', '/sync/push', {'events': [dict(ev(e1, s1, ''), server_uuid='', title='', deleted_at=now + 50, updated_at=now + 50)]})
st, p3 = call('GET', f"/sync/pull?since={p1['rev']}", token=V1)
check([e['uuid'] for e in p3['events']] == [e1] and p3['events'][0]['deleted_at'] is not None, 'Viewer nhận dòng xóa để xóa theo')

# ---- Thu hồi ----
st, rv = call('POST', f"/admin/viewer-tokens/{t1['id']}/revoke")
check(st == 200 and rv['revoked'], 'Admin thu hồi mã')
check(call('POST', f"/admin/viewer-tokens/{t1['id']}/revoke")[0] == 404, 'thu hồi lần hai → 404')
codes = {call(m, p, {} if m == 'POST' else None, token=V1)[0] for m, p in ENDPOINTS}
check(codes == {401}, f'mã đã thu hồi → 401 trên mọi endpoint ({codes})')
check(call('GET', '/sync/pull?since=0', token=V2)[0] == 200, 'mã khác vẫn dùng được')
st, lst = call('GET', '/admin/viewer-tokens')
check([x['label'] for x in lst['tokens']] == ['Laptop phụ'] and lst['tokens'][0]['last_seen_at'], 'danh sách bỏ mã đã thu hồi, có lần xem cuối')
check(call('POST', f"/admin/viewer-tokens/{t2['id']}/revoke")[0] == 200, 'dọn mã thứ hai')
print('ALL OK')
