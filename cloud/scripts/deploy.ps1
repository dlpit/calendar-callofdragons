# Triển khai Worker calendar-callofdragons (Cloudflare Workers + D1), phân quyền 0.5.0, Telegram/Discord.
# Gọi qua các file .bat trong thư mục cloud:
#   DEPLOY.bat    đăng nhập Cloudflare, D1 moc-sync + migration, nạp ADMIN_SECRET (xoay bỏ SYNC_SECRET cũ),
#                 deploy, cất mã Quản trị bằng DPAPI, để sẵn cấu hình Quản trị cho app, xóa file cấu hình dạng text
#   TELEGRAM.bat  đọc Bot Token trong clipboard, lấy Chat ID (bấm Start với bot nếu được hỏi), nạp secret,
#                 đổi tên + ảnh đại diện bot, gửi tin thử
#   DISCORD.bat   đọc Webhook URL trong clipboard, đổi tên + avatar webhook, nạp secret, gửi Embed thử
#   TEST.bat      kiểm tra phân quyền thật trên cloud: tạo mã "Chia sẻ thử nghiệm", thử Chỉ xem, rồi thu hồi
#   WIDGET.bat    bật feed công khai cho widget điện thoại (GET /widget/upcoming), mở các server ghi trong widget-servers.txt
#   WIDGET_OFF.bat tắt feed widget ngay (feed vẫn trả 200, rỗng)
# Không ghi token/secret vào log. Trạng thái từng bước: deploy-status.txt; log: deploy-log.txt.
param([ValidateSet('cloud', 'telegram', 'discord', 'test', 'notify', 'widget', 'widget-off')][string]$Mode = 'cloud')

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = New-Object System.Text.UTF8Encoding($false)
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$AppName = 'Calendar Callofdragons'
$WorkerName = 'calendar-callofdragons'
$D1Name = 'moc-sync'
$dataDir = Join-Path $env:USERPROFILE 'CalendarCallofdragons'
$legacyDir = Join-Path $env:USERPROFILE 'Moc'
# Mã Quản trị + URL, mã hóa DPAPI (chỉ user Windows này giải mã được). Thay cho file text cau-hinh-dong-bo.txt cũ
$adminStore = Join-Path $dataDir '.cau-hinh-quan-tri.dpapi'
$avatarPng = Join-Path (Split-Path -Parent $root) 'icon-source\avatar-512.png'
$avatarJpg = Join-Path (Split-Path -Parent $root) 'icon-source\avatar-512.jpg'
$utf8 = New-Object System.Text.UTF8Encoding($false)
$logPath = Join-Path $root 'deploy-log.txt'
$statusPath = Join-Path $root 'deploy-status.txt'
$writer = New-Object System.IO.StreamWriter($logPath, $true, $utf8)
$writer.AutoFlush = $true

function Log([string]$s) { $writer.WriteLine($s); Write-Host $s }
function Status([string]$s) {
    [System.IO.File]::WriteAllText($statusPath, "$Mode $s`r`n$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')`r`n", $utf8)
    Log "### $s"
}
# Gộp stderr vào stdout ở mức cmd (PowerShell 5.1 coi stderr của lệnh ngoài là lỗi)
function Run([string]$title, [string]$cmdline, [switch]$Quiet) {
    Status "RUN $title"
    Log "> $cmdline"
    $out = New-Object System.Collections.Generic.List[string]
    cmd /c "$cmdline 2>&1" | ForEach-Object { $out.Add("$_"); if (-not $Quiet) { Log "$_" } else { Write-Host "$_" } }
    $script:LastOut = $out -join "`n"
    if ($LASTEXITCODE -ne 0) {
        if ($Quiet) { $out | Select-Object -Last 20 | ForEach-Object { Log $_ } }
        throw "$title lỗi (mã thoát $LASTEXITCODE)"
    }
    return ($out -join "`n")
}
# Nạp secret qua stdin của wrangler: không xuất hiện trên dòng lệnh hay trong log
function Put-Secret([string]$name, [string]$value) {
    Status "RUN secret $name"
    $value | & npx.cmd wrangler secret put $name 2>&1 | ForEach-Object { Log "$_" }
    if ($LASTEXITCODE -ne 0) { throw "Không nạp được secret $name" }
}
function Protect([string]$plain) { ConvertTo-SecureString $plain -AsPlainText -Force | ConvertFrom-SecureString }
function Unprotect([string]$blob) {
    $bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR((ConvertTo-SecureString $blob.Trim()))
    try { [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr) } finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr) }
}
# Cấu hình Quản trị đã lưu: @{ URL; SECRET } hoặc $null
function Load-Admin {
    if (-not (Test-Path $adminStore)) { return $null }
    $o = (Unprotect (Get-Content $adminStore -Raw)) | ConvertFrom-Json
    return @{ URL = $o.url; SECRET = $o.secret }
}
function Save-Admin([string]$url, [string]$secret) {
    New-Item -ItemType Directory -Force $dataDir | Out-Null
    $blob = Protect (@{ url = $url; secret = $secret } | ConvertTo-Json -Compress)
    # File ẩn không ghi đè được bằng WriteAllText: bỏ thuộc tính ẩn trước
    if (Test-Path $adminStore) { (Get-Item $adminStore -Force).Attributes = 'Normal' }
    [System.IO.File]::WriteAllText($adminStore, $blob, (New-Object System.Text.ASCIIEncoding))
    (Get-Item $adminStore -Force).Attributes = 'Hidden'
}
# File text của bản 0.3.0/0.4.0 (URL + SYNC_SECRET), kể cả bản sao trong backup\
function Plaintext-Files {
    @($dataDir, $legacyDir) | Where-Object { Test-Path $_ } |
        ForEach-Object { Get-ChildItem $_ -Recurse -Force -File -Filter 'cau-hinh-dong-bo*.txt' -ErrorAction SilentlyContinue }
}
function Load-Legacy {
    foreach ($f in Plaintext-Files) {
        $h = @{}
        foreach ($l in (Get-Content $f.FullName -Encoding UTF8)) { if ($l -match '^(URL|SYNC_SECRET)=(.+)$') { $h[$Matches[1]] = $Matches[2].Trim() } }
        if ($h.SYNC_SECRET) { return $h }
    }
    return $null
}
# Để ngoài inbox: app tự nhận (whoami → Quản trị) rồi xóa file ngay, không cất mã vào processed\
function Write-Pending([string]$url, [string]$secret) {
    $cfg = @{ calendar_config = 1; role = 'admin'; sync = @{ url = $url; secret = $secret } } | ConvertTo-Json -Compress
    [System.IO.File]::WriteAllText((Join-Path $dataDir 'cloud-config.pending.json'), $cfg, $utf8)
}
function New-AdminSecret {
    $bytes = New-Object byte[] 32
    [System.Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
    return 'cca_' + [Convert]::ToBase64String($bytes).TrimEnd('=').Replace('+', '-').Replace('/', '_')
}
# Gọi Worker, trả về mã HTTP + JSON kể cả khi 4xx (Invoke-RestMethod của PowerShell 5.1 ném lỗi)
function Http([string]$method, [string]$url, [string]$token, $body = $null) {
    $req = [System.Net.HttpWebRequest]::Create($url)
    $req.Method = $method
    $req.Timeout = 30000
    $req.UserAgent = 'CalendarCallofdragons-deploy'
    if ($token) { $req.Headers.Add('Authorization', "Bearer $token") }
    if ($null -ne $body) {
        $bytes = [System.Text.Encoding]::UTF8.GetBytes(($body | ConvertTo-Json -Compress -Depth 6))
        $req.ContentType = 'application/json; charset=utf-8'
        $req.ContentLength = $bytes.Length
        $st = $req.GetRequestStream(); $st.Write($bytes, 0, $bytes.Length); $st.Close()
    } elseif ($method -eq 'POST') { $req.ContentLength = 0 }
    try { $res = $req.GetResponse() } catch [System.Net.WebException] {
        $res = $_.Exception.Response
        if (-not $res) { throw }
    }
    try {
        $raw = (New-Object System.IO.StreamReader($res.GetResponseStream(), [System.Text.Encoding]::UTF8)).ReadToEnd()
        $obj = $null
        try { $obj = $raw | ConvertFrom-Json } catch {}
        return [pscustomobject]@{ Code = [int]$res.StatusCode; Json = $obj; Raw = $raw }
    } finally { $res.Close() }
}
# `wrangler d1 list --json` có thể kèm dòng cảnh báo "[WARNING]": chỉ lấy khối JSON bắt đầu ở đầu dòng
function Find-D1 {
    $raw = (Run 'd1 list' 'npx.cmd wrangler d1 list --json' -Quiet) | Out-String
    $m = [regex]::Match($raw, '(?ms)^\[\s*$.*?^\]\s*$')
    $json = if ($m.Success) { $m.Value } elseif ($raw -match '(?m)^\[\]') { '[]' } else { throw "Không đọc được danh sách D1: $raw" }
    return ($json | ConvertFrom-Json) | Where-Object { $_.name -eq $D1Name } | Select-Object -First 1
}
# Đăng ký <tên>.workers.dev bằng chính token OAuth mà `wrangler login` đã lưu trên máy (giống lời nhắc của wrangler)
function Register-Subdomain([string]$account) {
    Status 'RUN đăng ký subdomain workers.dev'
    $cfgFile = @(
        (Join-Path $env:APPDATA 'xdg.config\.wrangler\config\default.toml'),
        (Join-Path $env:USERPROFILE '.wrangler\config\default.toml')
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $cfgFile) { throw 'Không thấy token đăng nhập của wrangler' }
    $tok = ([regex]::Match((Get-Content $cfgFile -Raw), 'oauth_token\s*=\s*"([^"]+)"')).Groups[1].Value
    if (-not $tok) { throw 'Không đọc được token đăng nhập của wrangler' }
    $suffix = -join ((48..57) + (97..122) | Get-Random -Count 4 | ForEach-Object { [char]$_ })
    foreach ($name in @('cod-calendar', "cod-calendar-$suffix")) {
        try {
            Invoke-RestMethod -Method Put -Uri "https://api.cloudflare.com/client/v4/accounts/$account/workers/subdomain" `
                -Headers @{ Authorization = "Bearer $tok" } -ContentType 'application/json' -Body (@{ subdomain = $name } | ConvertTo-Json) | Out-Null
            Log "Đã đăng ký $name.workers.dev"
            return
        } catch {
            Log "Không đăng ký được $name.workers.dev: $($_.Exception.Message)"
        }
    }
    throw 'Không đăng ký được subdomain workers.dev'
}
function Worker-Call([string]$method, [string]$path) {
    $cfg = Load-Admin
    if (-not $cfg -or -not $cfg.URL) { throw 'Chưa có mã Quản trị (chạy DEPLOY.bat trước)' }
    Invoke-RestMethod -Method $method -Uri "$($cfg.URL)$path" -Headers @{ Authorization = "Bearer $($cfg.SECRET)" } -TimeoutSec 30
}
# Mỗi lần `secret put` là một version mới, cần vài giây mới phủ hết edge: thử lại vài lần
function Send-Test([string]$channel) {
    $last = ''
    for ($i = 0; $i -lt 8; $i++) {
        Start-Sleep -Seconds 4
        try {
            $r = Worker-Call 'POST' "/test/$channel"
            if ($r.ok) { return }
            $last = $r.error
        } catch { $last = $_.Exception.Message }
        Log "Thử gửi $channel lần $($i + 1): $last"
    }
    throw "Gửi thử $channel lỗi: $last"
}
function Post-Json([string]$uri, $body, [string]$method = 'Post') {
    $bytes = [System.Text.Encoding]::UTF8.GetBytes(($body | ConvertTo-Json -Compress -Depth 5))
    Invoke-RestMethod -Method $method -Uri $uri -ContentType 'application/json; charset=utf-8' -Body $bytes -TimeoutSec 30
}
# Ảnh đại diện bot qua Bot API setMyProfilePhoto (multipart). PowerShell 5.1 không có -Form nên dùng HttpClient
function Set-BotPhoto([string]$api, [string]$jpg) {
    Add-Type -AssemblyName System.Net.Http
    $client = New-Object System.Net.Http.HttpClient
    try {
        $form = New-Object System.Net.Http.MultipartFormDataContent
        $form.Add((New-Object System.Net.Http.StringContent('{"type":"static","photo":"attach://avatar"}')), 'photo')
        $file = New-Object System.Net.Http.ByteArrayContent(, [System.IO.File]::ReadAllBytes($jpg))
        $file.Headers.ContentType = [System.Net.Http.Headers.MediaTypeHeaderValue]::Parse('image/jpeg')
        $form.Add($file, 'avatar', 'avatar.jpg')
        $res = $client.PostAsync("$api/setMyProfilePhoto", $form).Result
        $text = $res.Content.ReadAsStringAsync().Result
        if (-not $res.IsSuccessStatusCode) { throw "setMyProfilePhoto: $([int]$res.StatusCode) $text" }
    } finally { $client.Dispose() }
}

$code = 0
try {
    Log "===== $WorkerName $Mode $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss') ====="
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

    # Kiểm tra đúng file wrangler chứ không chỉ thư mục: SETUP_AND_BUILD.bat có thể đang cài node_modules cùng lúc
    if (-not (Test-Path 'node_modules\wrangler\package.json')) { Run 'npm ci' 'npm.cmd ci --no-audit --no-fund' | Out-Null }

    if ($Mode -eq 'cloud') {
        # ---------- 1. Đăng nhập Cloudflare ----------
        $who = ''
        try { $who = Run 'wrangler whoami' 'npx.cmd wrangler whoami' } catch { $who = $script:LastOut }
        if ($who -match 'not recognized') { throw 'Chưa cài xong wrangler (npm ci): chạy lại DEPLOY.bat' }
        if ($who -notmatch 'You are logged in') {
            Status 'WAIT_LOGIN Chrome sẽ mở trang Cloudflare: đăng nhập (nếu cần) rồi bấm Allow'
            # wrangler mở trình duyệt mặc định và chờ trang xác nhận gọi lại localhost:8976
            & npx.cmd wrangler login 2>&1 | ForEach-Object { Log "$_" }
            if ($LASTEXITCODE -ne 0) { throw 'Đăng nhập Cloudflare chưa xong' }
        }

        # ---------- 2. D1: dùng lại moc-sync để giữ toàn bộ lịch trên cloud ----------
        Status 'RUN d1'
        # CI=true: các lệnh d1 không dừng lại hỏi
        $env:CI = 'true'
        $db = Find-D1
        if (-not $db) {
            Run 'd1 create' "npx.cmd wrangler d1 create $D1Name" | Out-Null
            $db = Find-D1
        }
        if (-not $db) { throw "Không tạo được D1 $D1Name" }
        $toml = Get-Content 'wrangler.toml' -Raw -Encoding UTF8
        $toml = $toml -replace 'database_id = "[^"]*"', "database_id = `"$($db.uuid)`""
        [System.IO.File]::WriteAllText((Join-Path $root 'wrangler.toml'), $toml, $utf8)
        Log "D1 $D1Name`: $($db.uuid)"
        Run 'd1 migrate' "npx.cmd wrangler d1 migrations apply $D1Name --remote" | Out-Null
        Remove-Item Env:CI

        # ---------- 3. ADMIN_SECRET: xoay bỏ SYNC_SECRET cũ (từng hiện trong chat) ----------
        # Đọc mã cũ vào bộ nhớ trước khi xóa file text, để lát nữa kiểm tra cloud đã từ chối nó
        $legacy = Load-Legacy
        $saved = Load-Admin
        if ($saved -and "$($saved.SECRET)".StartsWith('cca_')) {
            $secret = $saved.SECRET
            Log 'Giữ nguyên ADMIN_SECRET đã xoay ở lần chạy trước'
        } else {
            $secret = New-AdminSecret
            Log 'Sinh ADMIN_SECRET mới (256 bit ngẫu nhiên)'
        }
        # Cất DPAPI ngay, trước khi nạp lên cloud: script dừng giữa chừng cũng không mất mã
        $prevUrl = if ($saved -and $saved.URL) { $saved.URL } elseif ($legacy) { $legacy.URL } else { '' }
        Save-Admin $prevUrl $secret
        # Nạp trước khi deploy code mới: code 0.5.0 chỉ đọc ADMIN_SECRET
        Put-Secret 'ADMIN_SECRET' $secret

        # ---------- 4. Deploy Worker 0.5.0 (tên lấy từ wrangler.toml) ----------
        try {
            $out = Run 'deploy' 'npx.cmd wrangler deploy'
        } catch {
            # Tài khoản chưa có subdomain workers.dev: wrangler chỉ hỏi khi chạy tay, ở đây đăng ký qua API rồi deploy lại
            $m = [regex]::Match($script:LastOut, 'dash\.cloudflare\.com/([0-9a-f]{32})/workers/onboarding')
            if (-not $m.Success) { throw }
            Register-Subdomain $m.Groups[1].Value
            $out = Run 'deploy' 'npx.cmd wrangler deploy'
        }
        $url = ([regex]::Match($out, "https://$WorkerName\.[a-z0-9-]+\.workers\.dev")).Value
        if (-not $url) { throw 'Deploy xong nhưng không đọc được URL workers.dev' }
        Log "Worker: $url"
        Save-Admin $url $secret

        # ---------- 5. Gỡ SYNC_SECRET khỏi Cloudflare (code mới đã bỏ qua nó, đây là dọn cho sạch) ----------
        Status 'RUN xóa secret SYNC_SECRET'
        # Gộp stderr ở mức cmd (PowerShell 5.1 coi stderr của lệnh ngoài là lỗi); chạy lại khi secret đã xóa thì API báo lỗi: bỏ qua
        $env:CI = 'true'
        $del = ''
        try { $del = (cmd /c "echo y| npx.cmd wrangler secret delete SYNC_SECRET 2>&1") | Out-String } catch { $del = "$_" }
        $delCode = $LASTEXITCODE
        Remove-Item Env:CI
        if ($delCode -eq 0) { Log 'Đã xóa SYNC_SECRET khỏi Worker' }
        elseif ($del -match '10056|not found|does not exist|failed') { Log 'SYNC_SECRET không còn trên Worker (đã xóa ở lần chạy trước)' }
        else { Log "WARN chưa xóa được SYNC_SECRET (Worker 0.5.0 không còn đọc nó): $(($del -split "`n" | Select-Object -Last 2) -join ' ')" }

        # ---------- 6. Kiểm tra: Quản trị vào được, mã cũ bị từ chối ----------
        Status 'RUN verify'
        # Hostname workers.dev mới có thể mất vài phút mới có chứng chỉ TLS; version mới cần vài giây phủ hết edge
        # (trong lúc đó request có thể rơi vào version cũ): đợi 3 lần liền whoami + status đều OK
        $streak = 0
        for ($i = 0; $i -lt 60 -and $streak -lt 3; $i++) {
            try {
                $r = Http 'GET' "$url/auth/whoami" $secret
                $s2 = Http 'GET' "$url/status" $secret
                if ($r.Code -eq 200 -and $r.Json.role -eq 'admin' -and $s2.Code -eq 200) { $streak++; $st = $s2.Json }
                else { $streak = 0; Log "Chờ Worker 0.5.0 phủ hết edge ($($i + 1)): whoami $($r.Code), status $($s2.Code)" }
            } catch { $streak = 0; Log "Chờ Worker online ($($i + 1)): $($_.Exception.Message)" }
            Start-Sleep -Seconds 5
        }
        if ($streak -lt 3) { throw 'Worker 0.5.0 chưa nhận ADMIN_SECRET ổn định sau ~5 phút' }
        Log "Quản trị OK: worker=$($st.worker), servers=$($st.servers), events=$($st.events), rev=$($st.rev), telegram=$($st.telegram), discord=$($st.discord)"
        if ($legacy -and $legacy.SYNC_SECRET) {
            $dead = $false
            for ($i = 0; $i -lt 6 -and -not $dead; $i++) {
                $codes = @('/auth/whoami', '/sync/pull?since=0') | ForEach-Object { (Http 'GET' "$url$_" $legacy.SYNC_SECRET).Code }
                $dead = -not ($codes | Where-Object { $_ -ne 401 })
                if (-not $dead) { Log "Mã cũ còn được nhận ($($codes -join ',')), chờ version mới phủ hết"; Start-Sleep -Seconds 8 }
            }
            if (-not $dead) { throw 'SYNC_SECRET cũ vẫn được Worker nhận' }
            Log 'Mã cũ SYNC_SECRET: 401 ở whoami + pull (đã vô hiệu)'
        }

        # ---------- 7. Giao mã mới cho app trên máy này, xóa mọi file cấu hình dạng text ----------
        Write-Pending $url $secret
        $files = @(Plaintext-Files)
        foreach ($f in $files) { Remove-Item -LiteralPath $f.FullName -Force }
        Log "Đã xóa $($files.Count) file cấu hình dạng text (cau-hinh-dong-bo*.txt)"
        Status "DONE $url (Quản trị: mã mới đã nạp, mã cũ 401)"
    }

    if ($Mode -eq 'telegram') {
        Status 'RUN đọc Bot Token từ clipboard'
        # Token chờ Start được giữ tạm bằng DPAPI (chỉ user Windows này giải mã được), xóa ngay khi xong
        $pending = Join-Path $dataDir '.telegram-token.pending'
        $token = "$(Get-Clipboard -Raw)".Trim()
        if ($token -match '^\d{6,12}:[A-Za-z0-9_-]{30,}$') {
            New-Item -ItemType Directory -Force -Path $dataDir | Out-Null
            ConvertTo-SecureString $token -AsPlainText -Force | ConvertFrom-SecureString | Set-Content -Path $pending -Encoding ASCII
            Set-Clipboard -Value ' '
        } elseif (Test-Path $pending) {
            $sec = Get-Content $pending -Raw | ConvertTo-SecureString
            $token = [Runtime.InteropServices.Marshal]::PtrToStringBSTR([Runtime.InteropServices.Marshal]::SecureStringToBSTR($sec))
        } else {
            throw 'Clipboard chưa có Bot Token của BotFather'
        }
        $api = "https://api.telegram.org/bot$token"
        $me = Invoke-RestMethod -Uri "$api/getMe" -TimeoutSec 20
        Log "Bot: @$($me.result.username)"
        # Tin Start cũ vẫn còn trong getUpdates (chưa xác nhận offset) nên thường lấy được ngay
        $chat = $null
        $until = (Get-Date).AddMinutes(30)
        $asked = $false
        while (-not $chat -and (Get-Date) -lt $until) {
            try {
                $up = Invoke-RestMethod -Uri "$api/getUpdates?timeout=25&allowed_updates=%5B%22message%22%5D" -TimeoutSec 40
                $msg = $up.result | Where-Object { $_.message.chat.type -eq 'private' } | Select-Object -Last 1
                if ($msg) { $chat = [string]$msg.message.chat.id }
            } catch { Start-Sleep -Seconds 5 }
            if (-not $chat -and -not $asked) {
                Status "WAIT_START Mở Telegram, vào @$($me.result.username) và gửi /start"
                $asked = $true
            }
        }
        if (-not $chat) { throw 'Chưa thấy tin nhắn gửi tới bot (chờ 30 phút) - gửi /start cho bot rồi chạy lại TELEGRAM.bat' }
        Log 'Đã lấy Chat ID'
        Put-Secret 'TELEGRAM_BOT_TOKEN' $token
        Put-Secret 'TELEGRAM_CHAT_ID' $chat

        # Tên + ảnh đại diện bot. Không chặn các bước sau nếu Telegram từ chối (vd đổi tên quá nhiều lần)
        $notes = @()
        Status 'RUN đổi tên bot'
        try { Post-Json "$api/setMyName" @{ name = $AppName } | Out-Null; Log "Đã đổi tên bot thành $AppName" }
        catch { $notes += 'tên bot'; Log "WARN setMyName: $($_.Exception.Message)" }
        try {
            Post-Json "$api/setMyShortDescription" @{ short_description = "Nhắc lịch sự kiện Call of Dragons từ app $AppName" } | Out-Null
        } catch { Log "WARN setMyShortDescription: $($_.Exception.Message)" }
        Status 'RUN đổi ảnh đại diện bot'
        try { Set-BotPhoto $api $avatarJpg; Log 'Đã đổi ảnh đại diện bot' }
        catch { $notes += 'ảnh đại diện'; Log "WARN ảnh đại diện: $($_.Exception.Message)" }

        Remove-Item $pending -Force -ErrorAction SilentlyContinue
        Send-Test 'telegram'
        if ($notes) { Status "DONE Telegram: đã gửi tin thử; cần đổi tay: $($notes -join ', ')" }
        else { Status 'DONE Telegram: đã gửi tin thử, đã đổi tên + ảnh bot' }
    }

    if ($Mode -eq 'discord') {
        Status 'RUN đọc Webhook URL từ clipboard'
        $hook = "$(Get-Clipboard -Raw)".Trim()
        if ($hook -notmatch '^https://(canary\.|ptb\.)?(discord|discordapp)\.com/api/webhooks/\d+/[A-Za-z0-9_-]+$') {
            throw 'Clipboard chưa có Webhook URL của Discord'
        }
        Set-Clipboard -Value ' '
        # Đổi tên + avatar bằng chính token trong URL webhook (Modify Webhook with Token)
        Status 'RUN đổi tên + avatar webhook'
        $avatar = 'data:image/png;base64,' + [Convert]::ToBase64String([System.IO.File]::ReadAllBytes($avatarPng))
        $w = Post-Json $hook @{ name = $AppName; avatar = $avatar } 'Patch'
        Log "Webhook: $($w.name), avatar=$([bool]$w.avatar)"
        Put-Secret 'DISCORD_WEBHOOK_URL' $hook
        Send-Test 'discord'
        Status 'DONE Discord: đã đổi tên + avatar webhook, đã gửi Embed thử'
    }

    if ($Mode -eq 'notify') {
        # Gửi thử Telegram + Discord bằng mã Quản trị (nhắc trước 5 phút, giờ VN + UTC)
        $n = Worker-Call 'GET' '/admin/notify'
        Log "Kênh: telegram connected=$($n.telegram.connected) enabled=$($n.telegram.enabled); discord connected=$($n.discord.connected) enabled=$($n.discord.enabled) role=$([bool]$n.discord.roleId)"
        foreach ($ch in 'telegram', 'discord') { Send-Test $ch; Log "Gửi thử $ch OK" }
        Status 'DONE Telegram OK, Discord OK (nhắc trước 5 phút, giờ VN + UTC)'
    }

    if ($Mode -eq 'widget' -or $Mode -eq 'widget-off') {
        # Mã Quản trị đọc thẳng từ .cau-hinh-quan-tri.dpapi vào bộ nhớ, không in ra log hay console
        $cfg = Load-Admin
        if (-not $cfg -or -not $cfg.URL) { throw 'Chưa có mã Quản trị (chạy DEPLOY.bat trước)' }
        $u = $cfg.URL
        $listFile = Join-Path $root 'widget-servers.txt'
        if ($Mode -eq 'widget') {
            $view = Http 'GET' "$u/admin/widget" $cfg.SECRET
            if ($view.Code -ne 200) { throw "GET /admin/widget lỗi $($view.Code) (Worker chưa có bản widget? chạy DEPLOY.bat)" }
            # Lần đầu: ghi sẵn mọi server đang có để Quản trị sửa (xóa dòng = ẩn server đó khỏi widget)
            if (-not (Test-Path $listFile)) {
                $lines = @('# Server hiện trên widget điện thoại: mỗi dòng "MÃ TÊN" (vd VIE 991). Xóa dòng để ẩn, rồi chạy lại WIDGET.bat.')
                $lines += @($view.Json.servers | ForEach-Object { "$($_.code) $($_.name)" })
                [System.IO.File]::WriteAllLines($listFile, $lines, $utf8)
                Log "Đã tạo widget-servers.txt với $(@($view.Json.servers).Count) server đang có"
            }
            $pick = @(Get-Content $listFile -Encoding UTF8 | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith('#') })
            if (-not $pick.Count) { throw 'widget-servers.txt không còn server nào (muốn tắt thì chạy WIDGET_OFF.bat)' }
            $r = Http 'POST' "$u/admin/widget" $cfg.SECRET @{ enabled = $true; notes = $false; servers = $pick }
            if ($r.Code -ne 200) { throw "Bật widget lỗi $($r.Code): $($r.Json.error)" }
            $open = @($r.Json.servers | Where-Object { $_.published } | ForEach-Object { "$($_.code) $($_.name)" })
            Log "Widget: bật, ghi chú tắt, mở $($open.Count) server: $($open -join ', ')"
        } else {
            $r = Http 'POST' "$u/admin/widget" $cfg.SECRET @{ enabled = $false }
            if ($r.Code -ne 200) { throw "Tắt widget lỗi $($r.Code): $($r.Json.error)" }
            Log 'Widget: đã tắt'
        }
        # Đọc lại feed công khai (không gửi mã nào), chờ cache 60 giây ở edge nếu cần
        $want = ($Mode -eq 'widget')
        $f = $null
        for ($i = 0; $i -lt 14; $i++) {
            $f = Http 'GET' "$u/widget/upcoming" $null
            if ($f.Code -eq 200 -and [bool]$f.Json.enabled -eq $want) { break }
            Start-Sleep -Seconds 6
        }
        if ($f.Code -ne 200 -or [bool]$f.Json.enabled -ne $want) { throw "Feed chưa đổi trạng thái (mã $($f.Code))" }
        if ($f.Raw -match 'ccv_|cca_|token|"note"') { throw 'Feed chứa trường không được phép' }
        $items = @($f.Json.items)
        $out = @("Calendar Callofdragons - widget $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')",
                 "Feed công khai: $u/widget/upcoming",
                 "Trạng thái: $(if ($want) { 'BẬT' } else { 'TẮT' }), server: $(@($f.Json.servers | ForEach-Object { $_.code + ' ' + $_.name }) -join ', ')",
                 "Mốc trong 48 giờ tới: $($items.Count)")
        $items | Select-Object -First 5 | ForEach-Object { $out += "  $($_.vn) giờ VN ($($_.utc) UTC)  $($_.code) $($_.name)  $($_.title)" }
        [System.IO.File]::WriteAllLines((Join-Path $root 'widget-result.txt'), $out, $utf8)
        $out | ForEach-Object { Log $_ }
        Status "DONE widget $(if ($want) { "bật, $(@($f.Json.servers).Count) server, $($items.Count) mốc" } else { 'tắt' })"
    }

    if ($Mode -eq 'test') {
        # Kiểm tra phân quyền thật trên cloud. Kết quả (không chứa mã) ghi vào test-result.txt
        $cfg = Load-Admin
        if (-not $cfg) { throw 'Chưa có mã Quản trị (chạy DEPLOY.bat trước)' }
        $u = $cfg.URL
        $results = New-Object System.Collections.Generic.List[string]
        $fails = 0
        function Check([string]$name, [bool]$ok) {
            $line = "$(if ($ok) { 'OK  ' } else { 'FAIL' }) $name"
            $results.Add($line); Log $line
            if (-not $ok) { $script:fails++ }
        }
        Status 'RUN kiểm tra Quản trị'
        $r = Http 'GET' "$u/auth/whoami" $cfg.SECRET
        Check 'Quản trị: whoami = admin' ($r.Code -eq 200 -and $r.Json.role -eq 'admin')
        $st = (Http 'GET' "$u/status" $cfg.SECRET).Json
        Check "Quản trị: /status ($($st.servers) server, $($st.events) sự kiện, telegram=$($st.telegram), discord=$($st.discord))" ($null -ne $st.rev)
        $full = Http 'GET' "$u/sync/pull?since=0" $cfg.SECRET
        $liveServers = @($full.Json.servers | Where-Object { $null -eq $_.deleted_at })
        $liveEvents = @($full.Json.events | Where-Object { $null -eq $_.deleted_at })
        Check "Quản trị: pull đủ dữ liệu ($($liveServers.Count) server, $($liveEvents.Count) sự kiện, $(@($full.Json.states).Count) trạng thái)" ($full.Code -eq 200 -and $liveServers.Count -gt 0)
        foreach ($bad in @("ccv_$('x' * 43)", ('z' * 48))) { Check 'Mã giả: 401' ((Http 'GET' "$u/sync/pull?since=0" $bad).Code -eq 401) }

        # Mã Chỉ xem thử nghiệm: chỉ server đầu tiên, không kèm ghi chú server
        Status 'RUN tạo mã Chia sẻ thử nghiệm'
        # Server có nhiều sự kiện nhất (nhưng không phải tất cả), để phép lọc theo server thật sự được thử
        $pick = $liveServers | Sort-Object { $id = $_.uuid; @($liveEvents | Where-Object { $_.server_uuid -eq $id }).Count } -Descending | Select-Object -First 1
        $created = Http 'POST' "$u/admin/viewer-tokens" $cfg.SECRET @{ label = 'Chia sẻ thử nghiệm'; allowed_server_ids = @($pick.uuid); include_server_notes = $false }
        Check "Quản trị: tạo mã 'Chia sẻ thử nghiệm' cho server $($pick.code) $($pick.name)" ($created.Code -eq 200 -and "$($created.Json.token)".StartsWith('ccv_'))
        $vt = $created.Json.token
        $vid = $created.Json.id
        try {
            Status 'RUN thử mã Chỉ xem'
            $w = Http 'GET' "$u/auth/whoami" $vt
            Check 'Chỉ xem: whoami = viewer, đúng 1 server' ($w.Code -eq 200 -and $w.Json.role -eq 'viewer' -and @($w.Json.allowedServerIds).Count -eq 1)
            $v = Http 'GET' "$u/sync/pull?since=0" $vt
            $vs = @($v.Json.servers | Where-Object { $null -eq $_.deleted_at })
            $ve = @($v.Json.events | Where-Object { $null -eq $_.deleted_at })
            $expect = @($liveEvents | Where-Object { $_.server_uuid -eq $pick.uuid }).Count
            Check "Chỉ xem: pull chỉ có server được chia sẻ ($($vs.Count) server, $($ve.Count)/$expect sự kiện)" ($v.Code -eq 200 -and $vs.Count -eq 1 -and $vs[0].uuid -eq $pick.uuid -and $ve.Count -eq $expect -and -not ($ve | Where-Object { $_.server_uuid -ne $pick.uuid }))
            $leak = @('notify_telegram', 'notify_discord', 'discord_role_id', 'done_at', 'snooze_until') | Where-Object { $v.Raw -match "`"$_`"" }
            Check "Chỉ xem: không có trường nhạy cảm$(if ($leak) { " (lộ: $($leak -join ', '))" })" (-not $leak -and @($v.Json.states).Count -eq 0)
            $evIds = @($ve | ForEach-Object { $_.uuid })
            $wantNotes = @($full.Json.notes | Where-Object { $null -eq $_.deleted_at -and $_.event_uuid -and $evIds -contains $_.event_uuid }).Count
            $gotNotes = @($v.Json.notes | Where-Object { $null -eq $_.deleted_at -and $_.event_uuid }).Count
            Check "Chỉ xem: có ghi chú sự kiện của server được chia sẻ ($gotNotes/$wantNotes)" ($gotNotes -eq $wantNotes)
            $serverNotes = @($v.Json.notes | Where-Object { $null -eq $_.deleted_at -and -not $_.event_uuid })
            Check 'Chỉ xem: không có ghi chú server (mã không cho phép)' ($serverNotes.Count -eq 0)
            Check 'Chỉ xem: role trong pull = viewer' ($v.Json.role -eq 'viewer')
            $empty = @{ servers = @(); events = @(); states = @(); notes = @() }
            foreach ($t in @(@('POST', '/sync/push', $empty), @('POST', '/test/telegram', $null), @('POST', '/test/discord', $null),
                             @('GET', '/admin/viewer-tokens', $null), @('POST', '/admin/viewer-tokens', @{ label = 'x' }),
                             @('GET', '/admin/notify', $null), @('POST', '/admin/notify', @{ discord = $false }),
                             @('GET', '/admin/widget', $null), @('POST', '/admin/widget', @{ enabled = $false }),
                             @('POST', "/admin/viewer-tokens/$vid/revoke", $null), @('GET', '/status', $null))) {
                $c = (Http $t[0] "$u$($t[1])" $vt $t[2]).Code
                Check "Chỉ xem: $($t[0]) $($t[1]) bị chặn ($c)" ($c -eq 403)
            }
            $wf = Http 'GET' "$u/widget/upcoming" $null
            Check "Widget: feed công khai 200 không cần mã, không chứa mã/ghi chú (enabled=$($wf.Json.enabled))" ($wf.Code -eq 200 -and $wf.Raw -notmatch 'ccv_|cca_|token|"note"')
            $list = Http 'GET' "$u/admin/viewer-tokens" $cfg.SECRET
            $mine = @($list.Json.tokens | Where-Object { $_.id -eq $vid })
            Check 'Quản trị: danh sách mã không chứa mã thật' ($list.Code -eq 200 -and $mine.Count -eq 1 -and $list.Raw -notmatch 'ccv_' -and $list.Raw -notmatch 'token_hash')
        } finally {
            # Mã thử nghiệm không để lại: thu hồi ngay (kể cả khi kiểm tra lỗi giữa chừng)
            if ($vid) {
                $rv = Http 'POST' "$u/admin/viewer-tokens/$vid/revoke" $cfg.SECRET
                Check 'Quản trị: thu hồi mã thử nghiệm' ($rv.Code -eq 200)
                Check 'Chỉ xem: mã đã thu hồi bị 401 (whoami + pull)' (((Http 'GET' "$u/auth/whoami" $vt).Code -eq 401) -and ((Http 'GET' "$u/sync/pull?since=0" $vt).Code -eq 401))
            }
            $vt = $null
        }
        $results.Insert(0, "Calendar Callofdragons 0.6.0 - kiểm tra phân quyền $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss') - $u")
        [System.IO.File]::WriteAllLines((Join-Path $root 'test-result.txt'), $results, $utf8)
        if ($fails) { throw "$fails kiểm tra lỗi (xem test-result.txt)" }
        Status "DONE $($results.Count - 1) kiểm tra phân quyền OK, mã thử nghiệm đã thu hồi"
    }
} catch {
    Status "FAIL $($_.Exception.Message)"
    $code = 1
} finally {
    $writer.Close()
}
exit $code
