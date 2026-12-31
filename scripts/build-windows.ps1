# Đóng gói bản cài Calendar Callofdragons (NSIS .exe) trên Windows. Gọi qua BUILD_WINDOWS.bat ở thư mục gốc.
#   BUILD_WINDOWS.bat                    build với icon mặc định
#   BUILD_WINDOWS.bat "C:\...\anh.png"   thay icon app + khay hệ thống bằng ảnh rồi build
#   BUILD_WINDOWS.bat pick-icon          chọn ảnh từ thư mục Pictures
#   BUILD_WINDOWS.bat reset-icon         quay về icon mặc định  rồi build
param([string]$Icon = '')

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$MinNode = [version]'20.19.0'   # Vite 8 cần Node 20.19+
$MinRust = [version]'1.97.0'    # phiên bản Rust thấp nhất mà cây thư viện hiện tại yêu cầu
$Assets = [Environment]::GetFolderPath('MyPictures')

function Step($msg) { Write-Host "`n==> $msg" -ForegroundColor Cyan }
function Fail($msg, $hint) {
    Write-Host "`n[LỖI] $msg" -ForegroundColor Red
    if ($hint) { Write-Host $hint -ForegroundColor Yellow }
    exit 1
}
function Ver($text) {
    # "v22.11.0" hay "rustc 1.97.1 (abc 2026-..)" -> [version]
    if ($text -match '(\d+)\.(\d+)\.(\d+)') { return [version]"$($Matches[1]).$($Matches[2]).$($Matches[3])" }
    return [version]'0.0.0'
}

# ---------- 1. Kiểm tra công cụ ----------
Step 'Kiểm tra Node.js'
if (-not (Get-Command node -ErrorAction SilentlyContinue)) {
    Fail 'Chưa cài Node.js.' 'Cài bằng lệnh: winget install OpenJS.NodeJS.LTS   (mở lại cửa sổ này sau khi cài)'
}
$node = Ver (node --version)
if ($node -lt $MinNode) { Fail "Node $node quá cũ, cần $MinNode trở lên." 'Cập nhật: winget upgrade OpenJS.NodeJS.LTS' }
Write-Host "Node $node"

Step 'Kiểm tra Rust'
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Fail 'Chưa cài Rust.' "Cài bằng: winget install Rustlang.Rustup`nRồi chạy: rustup default stable-msvc   (mở lại cửa sổ này sau khi cài)"
}
$rustc = rustc -vV
$rust = Ver ($rustc | Select-Object -First 1)
if ($rust -lt $MinRust) { Fail "Rust $rust quá cũ, cần $MinRust trở lên." 'Cập nhật: rustup update stable' }
$hostLine = ($rustc | Where-Object { $_ -like 'host:*' })
if ($hostLine -notlike '*msvc*') {
    Fail "Rust đang dùng toolchain '$hostLine', bản cài Windows cần MSVC." 'Chạy: rustup default stable-msvc'
}
Write-Host "Rust $rust ($hostLine)"

Step 'Kiểm tra Visual Studio Build Tools (MSVC + Windows SDK)'
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vc = $null
if (Test-Path $vswhere) {
    $vc = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
}
if (-not $vc) {
    Fail 'Chưa có bộ biên dịch C++ của Microsoft (MSVC).' ('Cài bằng: winget install Microsoft.VisualStudio.2022.BuildTools --override ' +
        '"--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"')
}
Write-Host "MSVC: $vc"

$wv2 = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
$wv2User = 'HKCU:\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
if (-not ((Test-Path $wv2) -or (Test-Path $wv2User))) {
    Write-Host 'Chưa thấy WebView2 Runtime. Bản cài sẽ tự tải khi cài, máy cần có mạng.' -ForegroundColor Yellow
}

# ---------- 2. Cài thư viện JS (bước icon cũng cần) ----------
Step 'Cài thư viện JavaScript'
if (Test-Path 'node_modules') { npm.cmd install --no-audit --no-fund } else { npm.cmd ci --no-audit --no-fund }
if ($LASTEXITCODE -ne 0) { Fail 'npm install lỗi.' 'Thử xóa thư mục node_modules rồi chạy lại.' }

# ---------- 3. Icon ----------
if ($Icon -eq 'pick-icon') {
    Add-Type -AssemblyName System.Windows.Forms
    $dlg = New-Object System.Windows.Forms.OpenFileDialog
    $dlg.Title = 'Chọn ảnh làm icon cho Calendar Callofdragons'
    $dlg.Filter = 'Ảnh|*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.ico|Tất cả|*.*'
    if (Test-Path $Assets) { $dlg.InitialDirectory = $Assets }
    if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { $Icon = $dlg.FileName }
    else { Write-Host 'Không chọn ảnh, giữ icon hiện tại.'; $Icon = '' }
}
if ($Icon -eq 'reset-icon') {
    Step 'Khôi phục icon mặc định'
    & (Join-Path $PSScriptRoot 'use-icon.ps1') -Reset
} elseif ($Icon) {
    Step "Thay icon bằng $Icon"
    & (Join-Path $PSScriptRoot 'use-icon.ps1') -Image $Icon
}

# ---------- 4. Kiểm tra nhanh trước khi build ----------
Step 'Kiểm tra mã nguồn (svelte-check + test frontend)'
npm.cmd run check
if ($LASTEXITCODE -ne 0) { Fail 'svelte-check báo lỗi.' }
npm.cmd test
if ($LASTEXITCODE -ne 0) { Fail 'Test frontend lỗi.' }

# ---------- 5. Build ----------
Step 'Build bản phát hành + bản cài NSIS (lần đầu mất 5-15 phút)'
npm.cmd run tauri build
if ($LASTEXITCODE -ne 0) { Fail 'tauri build lỗi.' 'Xem thông báo phía trên. Lỗi tải NSIS/WiX thường do mạng, chạy lại là được.' }

$out = Join-Path $root 'target\release\bundle\nsis'
$setup = Get-ChildItem $out -Filter '*-setup.exe' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $setup) { Fail "Không thấy file cài trong $out" }
Write-Host "`nXong: $($setup.FullName)" -ForegroundColor Green
Write-Host 'Bản cài chưa ký số nên Windows SmartScreen có thể hỏi: bấm "More info" > "Run anyway".'
Start-Process explorer.exe "/select,`"$($setup.FullName)`""
