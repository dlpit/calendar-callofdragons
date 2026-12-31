"""Test tích hợp Worker chạy local: python3 test/integration.py <base_url> <secret> <mock_log>.
Cần `wrangler dev --local --test-scheduled` với TELEGRAM_API/DISCORD_WEBHOOK_URL trỏ vào máy chủ giả."""
import json, sys, time, uuid, urllib.request, urllib.error

BASE, SECRET, MOCK = sys.argv[1], sys.argv[2], sys.argv[3]
MIN = 60_000

def call(method, path, body=None, secret=SECRET):
    req = urllib.request.Request(BASE + path, method=method, data=json.dumps(body).encode() if body is not None else None,
                                 headers={'authorization': f'Bearer {secret}', 'content-type': 'application/json'})
    try:
        with urllib.request.urlopen(req) as r: return r.status, json.loads(r.read())
    except urllib.error.HTTPError as e: return e.code, json.loads(e.read())

def mock():
    try: return [json.loads(l) for l in open(MOCK)]
    except FileNotFoundError: return []

def check(cond, msg):
    print(('OK   ' if cond else 'FAIL ') + msg)
    if not cond: sys.exit(1)

now = int(time.time() * 1000)
su, eu, e2, e3 = (str(uuid.uuid4()) for _ in range(4))
server = dict(uuid=su, code='VIE', name='991', color='s1', utc_offset_min=0, sort_order=1, notify_discord=False, discord_role_id=None, updated_at=now, deleted_at=None)
def event(u, title, start, t, **kw):
    e = dict(uuid=u, server_uuid=su, title=title, start_utc=start, duration_min=0, recurrence=None, until_utc=None, remind_offsets=[0],
             sound=True, is_major=False, notify_telegram=True, notify_discord=None, updated_at=t, deleted_at=None); e.update(kw); return e

check(call('GET', '/sync/pull?since=0', secret='sai')[0] == 401, 'sai secret bị chặn 401')
check(call('POST', '/sync/push', {'events': [{'uuid': 'x'}]})[0] == 400, 'dòng bẩn bị từ chối 400')
too_many = {'states': [dict(event_uuid=eu, occ_utc=i, done_at=None, skipped=False, snooze_until=None, updated_at=now) for i in range(41)]}
check(call('POST', '/sync/push', too_many)[0] == 400, 'quá 40 dòng/lần bị từ chối')

st, r1 = call('POST', '/sync/push', {'servers': [server], 'events': [event(eu, 'A', now + 3 * MIN, now)]})
check(st == 200 and r1['rev'] == 1, f'push đầu tiên rev=1 ({r1})')
st, p = call('GET', '/sync/pull?since=0')
check(len(p['servers']) == 1 and len(p['events']) == 1 and p['rev'] == 1 and p['servers'][0]['notify_discord'] is False, 'pull từ 0 thấy đủ dữ liệu, bool đúng kiểu')
check(call('GET', '/sync/pull?since=1')[1]['events'] == [], 'pull từ rev hiện tại không trả gì')

# Xung đột 2 máy: máy B sửa sau (updated_at lớn hơn) thắng, máy A gửi bản cũ hơn thì bị bỏ
call('POST', '/sync/push', {'events': [event(eu, 'A sửa trên máy B', now + 3 * MIN, now + 10)]})
call('POST', '/sync/push', {'events': [event(eu, 'A bản cũ từ máy A', now + 3 * MIN, now + 5)]})
check(call('GET', '/sync/pull?since=0')[1]['events'][0]['title'] == 'A sửa trên máy B', 'xung đột: bản sửa mới hơn thắng')

# Xóa thì không hồi sinh, kể cả bản sửa có giờ mới hơn tới sau
call('POST', '/sync/push', {'events': [event(e2, 'B', now + 3 * MIN, now, deleted_at=now + 1, updated_at=now + 1)]})
call('POST', '/sync/push', {'events': [event(e2, 'B hồi sinh?', now + 3 * MIN, now + 999)]})
b = [e for e in call('GET', '/sync/pull?since=0')[1]['events'] if e['uuid'] == e2][0]
check(b['deleted_at'] is not None and b['title'] == 'B', 'xóa không bị hồi sinh bởi bản sửa đến sau')

# Cron 0.6.0: nhắc đúng một lần trước 5 phút (bỏ qua remind_offsets cũ), tôn trọng tick xong, kênh chỉnh một chỗ
open(MOCK, 'w').close()
sb, e4, e5 = (str(uuid.uuid4()) for _ in range(3))
srv_b = dict(server, uuid=sb, code='RFF', name='283', color='s3', sort_order=2, updated_at=now + 20)
def scheduled():
    urllib.request.urlopen(f'{BASE}/__scheduled?cron=*+*+*+*+*').read()
    time.sleep(1.5)
# Giờ bắt đầu sau 5 phút + vài giây: mốc nhắc rơi vào vài giây tới; chờ qua rồi mới gọi cron (cron lấy giờ thật)
start = int(time.time() * 1000) + 5 * MIN + 2500
call('POST', '/sync/push', {'servers': [srv_b], 'events': [
    event(eu, 'Nhắc Telegram', start, now + 20, remind_offsets=[180, 30], notify_telegram=False),
    event(e3, 'Đã tick xong', start, now + 20, server_uuid=sb),
    event(e4, 'Nhắc server RFF', start, now + 20, server_uuid=sb),
], 'states': [dict(event_uuid=e3, occ_utc=start, done_at=now, skipped=False, snooze_until=None, updated_at=now + 20)]})
time.sleep(3)
scheduled()
m = mock()
tg = [x for x in m if '/sendMessage' in x['path']]
dc = [x for x in m if x['path'].startswith('/discord')]
check(len(tg) == 1, f'các lời nhắc cùng phút gom vào 1 tin Telegram ({len(tg)})')
t = tg[0]['body']['text']
check('Nhắc Telegram sau 5 phút' in t and 'Nhắc server RFF sau 5 phút' in t and 'Đã tick xong' not in t,
      'nhắc trước 5 phút (bỏ qua remind_offsets/cờ Telegram cũ), bỏ việc đã tick')
check('giờ VN · ' in t and ' UTC' in t and 'giờ server' not in t, 'tin có giờ VN + giờ UTC, không còn "giờ server"')
check(tg[0]['body']['chat_id'] == '42' and tg[0]['body']['parse_mode'] == 'HTML', 'Telegram đúng chat id, HTML')
check(len(dc) == 1 and len(dc[0]['body']['embeds']) == 2, 'Discord mặc định bật: mỗi sự kiện một Embed (2), không gửi việc đã tick')
emb = dc[0]['body']['embeds'][0]
check(f'<t:{start // 1000}:R>' in emb['description'] and 'content' not in dc[0]['body'], 'Embed có đếm ngược, không ping khi chưa có Role ID')
check(dc[0]['body']['username'] == 'Calendar Callofdragons', 'webhook hiện tên Calendar Callofdragons')
scheduled()
check(len([x for x in mock() if '/sendMessage' in x['path']]) == 1, 'cron chạy lại không bắn trùng')

# Kênh nhắc chỉnh một chỗ: tắt Telegram, Discord ping role
st, n0 = call('GET', '/admin/notify')
check(st == 200 and n0['telegram'] == {'connected': True, 'enabled': True} and n0['discord']['enabled'] and n0['discord']['roleId'] is None,
      'cấu hình kênh mặc định: mọi kênh đã kết nối đều bật')
check(call('POST', '/admin/notify', {'discordRoleId': '@everyone'})[0] == 400, 'Role ID sai bị từ chối 400')
st, n1 = call('POST', '/admin/notify', {'telegram': False, 'discordRoleId': '123456789012345678'})
check(st == 200 and not n1['telegram']['enabled'] and n1['discord']['roleId'] == '123456789012345678', 'lưu: tắt Telegram, Role ID')
start2 = int(time.time() * 1000) + 5 * MIN + 2500
call('POST', '/sync/push', {'events': [event(e5, 'Rally Behemoth', start2, now + 40, notify_discord=False)]})
time.sleep(3)
scheduled()
m = mock()
dc = [x for x in m if x['path'].startswith('/discord')]
check(len([x for x in m if '/sendMessage' in x['path']]) == 1, 'Telegram tắt thì không gửi')
check(len(dc) == 2 and 'content' not in dc[1]['body'] and dc[1]['body']['allowed_mentions']['roles'] == []
      and dc[1]['body']['embeds'][0]['title'] == 'Rally Behemoth sau 5 phút' and dc[1]['body']['embeds'][0]['color'] == 0xF2B33D,
      'Discord không tag role nào (kể cả Role ID cũ còn lưu), bỏ qua cờ Discord riêng của sự kiện, màu server')
call('POST', '/admin/notify', {'telegram': True, 'discordRoleId': None})
check(call('GET', '/admin/notify')[1]['discord']['roleId'] is None, 'xóa Role ID')

open(MOCK, 'w').close()
check(call('POST', '/test/telegram')[1]['ok'] and call('POST', '/test/discord')[1]['ok'], 'endpoint gửi thử Telegram/Discord')
m = mock()
tt = [x for x in m if '/sendMessage' in x['path']][0]['body']['text']
td = [x for x in m if x['path'].startswith('/discord')][0]['body']
check('sau 5 phút' in tt and 'giờ VN · ' in tt, 'tin thử Telegram: nhắc 5 phút, giờ VN + UTC')
check(td['allowed_mentions']['roles'] == [] and td['embeds'], 'tin thử Discord không ping role')
st, s = call('GET', '/status')
check(s['telegram'] and s['discord'] and s['events'] == 4 and s['notify'] == {'telegram': True, 'discord': True, 'discord_role': False}, f'status: {s}')
check(s['worker'] == 'calendar-callofdragons' and s['cron_self'], 'status có nhịp cron riêng của Worker')
check(json.loads(urllib.request.urlopen(f'{BASE}/health').read())['service'] == 'calendar-callofdragons', 'health trả tên Worker')
print('ALL OK')
