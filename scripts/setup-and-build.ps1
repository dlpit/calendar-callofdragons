# Cài đủ môi trường còn thiếu (Rust MSVC, VS Build Tools C++, Windows SDK), chạy toàn bộ test rồi build bản cài
# NSIS của Calendar Callofdragons.
# Chạy qua SETUP_AND_BUILD.bat ở thư mục gốc dự án. Không dừng chờ phím.
# Ghi log ra build-log.txt và trạng thái từng bước ra build-status.txt (để theo dõi từ xa).
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$MinRust = [version]'1.97.0'
$logPath = Join-Path $root 'build-log.txt'
$statusPath = Join-Path $root 'build-status.txt'
$utf8 = New-Object System.Text.UTF8Encoding($false)
$writer = New-Object System.IO.StreamWriter($logPath, $false, $utf8)
$writer.AutoFlush = $true

function Log([string]$s) { $writer.WriteLine($s); Write-Host $s }
function Status([string]$s) {
    [System.IO.File]::WriteAllText($statusPath, "$s`r`n$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')`r`n", $utf8)
    Log "### $s"
}
# Chạy lệnh qua cmd để gộp stderr vào stdout ở mức hệ điều hành (PowerShell 5.1 coi stderr là lỗi)
function Run([string]$title, [string]$cmdline) {
    Status "RUN $title"
    Log "> $cmdline"
    cmd /c "$cmdline 2>&1" | ForEach-Object { Log "$_" }
    $code = $LASTEXITCODE
    if ($code -ne 0) { throw "$title lỗi (mã thoát $code)" }
}
# winget/rustup vừa cài xong thì PATH của phiên này chưa có: đọc lại từ registry và thêm .cargo\bin
function Refresh-Path {
    $machine = [Environment]::GetEnvironmentVariable('Path', 'Machine')
    $user = [Environment]::GetEnvironmentVariable('Path', 'User')
    $env:Path = "$machine;$user"
    $cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
    if (($env:Path -split ';') -notcontains $cargoBin) { $env:Path = "$cargoBin;$env:Path" }
}
function Ver([string]$text) {
    if ($text -match '(\d+)\.(\d+)\.(\d+)') { return [version]"$($Matches[1]).$($Matches[2]).$($Matches[3])" }
    return [version]'0.0.0'
}
function Find-VC {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (-not (Test-Path $vswhere)) { return $null }
    $p = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if ($p) { return ($p | Select-Object -First 1) }
    return $null
}
function Has-WinSdk {
    $lib = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\Lib'
    if (-not (Test-Path $lib)) { return $false }
    return [bool](Get-ChildItem $lib -Directory | Where-Object { Test-Path (Join-Path $_.FullName 'um\x64\kernel32.lib') })
}

$code = 0
try {
    Log "Calendar Callofdragons: cài môi trường + test + build, bắt đầu $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')"
    Log "Thư mục: $root"

    # ---------- 1. Node ----------
    Status 'CHECK node'
    if (-not (Get-Command node -ErrorAction SilentlyContinue)) { throw 'Chưa có Node.js trong PATH.' }
    Log "Node $(node --version)"

    # ---------- 2. VS Build Tools (C++) + Windows SDK ----------
    # Làm trước Rust: rustup-init không thấy MSVC sẽ tự đề nghị cài cả Visual Studio Community
    Status 'CHECK msvc'
    $vc = Find-VC
    if (-not $vc) {
        Status 'WAIT_UAC Visual Studio Build Tools: Windows sẽ hỏi quyền admin, bấm Yes'
        & winget install --id Microsoft.VisualStudio.2022.BuildTools -e --accept-source-agreements --accept-package-agreements `
            --override '--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended'
        Log "winget BuildTools: mã thoát $LASTEXITCODE"
        $vc = Find-VC
        if (-not $vc) { throw 'Chưa cài được Visual Studio Build Tools (C++). Có thể hộp thoại UAC đã bị từ chối.' }
    }
    Log "MSVC: $vc"
    if (-not (Has-WinSdk)) {
        Status 'WAIT_UAC Windows SDK: Windows sẽ hỏi quyền admin, bấm Yes'
        $setup = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\setup.exe'
        & $setup modify --installPath "$vc" --add Microsoft.VisualStudio.Component.Windows11SDK.22621 --passive --wait --norestart
        Log "VS installer modify: mã thoát $LASTEXITCODE"
        if (-not (Has-WinSdk)) { throw 'Chưa có Windows SDK (kernel32.lib).' }
    }
    Log 'Windows SDK: có'

    # ---------- 3. Rust (MSVC) ----------
    Refresh-Path
    if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) {
        Status 'INSTALL rustup (winget)'
        & winget install --id Rustlang.Rustup -e --accept-source-agreements --accept-package-agreements
        Log "winget rustup: mã thoát $LASTEXITCODE"
        Refresh-Path
        if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) { throw 'Cài Rustup xong nhưng chưa thấy lệnh rustup.' }
    }
    Run 'rustup default stable-msvc' 'rustup default stable-msvc'
    Run 'rustup update stable-msvc' 'rustup update stable-msvc'
    Refresh-Path
    $rustcV = (rustc -V)
    Log $rustcV
    if ((Ver $rustcV) -lt $MinRust) { throw "Rust $(Ver $rustcV) thấp hơn $MinRust." }
    $hostLine = (rustc -vV | Where-Object { $_ -like 'host:*' })
    Log $hostLine
    if ($hostLine -notlike '*msvc*') { throw "Toolchain đang là '$hostLine', cần MSVC." }

    # ---------- 4. Thư viện JS + kiểm tra ----------
    if (Test-Path 'node_modules') { Run 'npm install' 'npm.cmd install --no-audit --no-fund' }
    else { Run 'npm ci' 'npm.cmd ci --no-audit --no-fund' }
    Run 'svelte-check' 'npm.cmd run check'
    Run 'test frontend' 'npm.cmd test'
    # Test Worker (lịch lặp, định dạng tin Telegram/Discord)
    if (-not (Test-Path 'cloud\node_modules')) { Run 'npm ci (cloud)' 'npm.cmd --prefix cloud ci --no-audit --no-fund' }
    Run 'test Worker' 'npm.cmd --prefix cloud test'

    # ---------- 4b. Test Rust trên đúng toolchain MSVC ----------
    Run 'rustup clippy' 'rustup component add clippy'
    Run 'cargo test' 'cargo test --workspace'
    Run 'cargo clippy' 'cargo clippy --workspace --all-targets -- -D warnings'

    # ---------- 5. Build ----------
    Run 'tauri build' 'npm.cmd run tauri build'

    $out = Join-Path $root 'target\release\bundle\nsis'
    $exe = Get-ChildItem $out -Filter '*-setup.exe' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $exe) { throw "Build xong nhưng không thấy file *-setup.exe trong $out" }
    Status "DONE $($exe.FullName)"
    Start-Process explorer.exe "/select,`"$($exe.FullName)`""
} catch {
    Status "FAIL $($_.Exception.Message)"
    Log ($_ | Out-String)
    $code = 1
} finally {
    $writer.Close()
}
if ($code) { exit $code }
