# Đo nhanh RAM/CPU của Calendar Callofdragons trên Windows: cộng cả cây tiến trình calendar-callofdragons.exe
# + các tiến trình msedgewebview2.exe con.
#   MEASURE_RAM_CPU.bat            đo 30 giây, mỗi giây một mẫu
#   MEASURE_RAM_CPU.bat 120 2      đo 120 giây, 2 giây một mẫu
# Kết quả in ra màn hình và lưu CSV vào thư mục measure-results cạnh script.
param([int]$Seconds = 30, [double]$Interval = 1)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$cores = [Environment]::ProcessorCount

function Get-AppTree {
    $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CreationDate
    $roots = @($all | Where-Object { $_.Name -ieq 'calendar-callofdragons.exe' })
    if (-not $roots.Count) { return @() }
    $children = @{}
    foreach ($p in $all) {
        $k = [int]$p.ParentProcessId
        if (-not $children.ContainsKey($k)) { $children[$k] = New-Object System.Collections.ArrayList }
        [void]$children[$k].Add($p)
    }
    # Duyệt rộng từ exe của app: WebView2 browser là con của nó, renderer/GPU là cháu
    $tree = New-Object System.Collections.ArrayList
    $queue = New-Object System.Collections.Queue
    foreach ($r in $roots) { $queue.Enqueue($r) }
    $seen = @{}
    while ($queue.Count) {
        $p = $queue.Dequeue()
        if ($seen.ContainsKey([int]$p.ProcessId)) { continue }
        $seen[[int]$p.ProcessId] = $true
        [void]$tree.Add($p)
        $kids = $children[[int]$p.ProcessId]
        # PID có thể được tái dùng: chỉ nhận con sinh ra sau cha
        if ($kids) { foreach ($c in $kids) { if ($c.CreationDate -ge $p.CreationDate) { $queue.Enqueue($c) } } }
    }
    return $tree
}

$tree = Get-AppTree
if (-not $tree.Count) {
    Write-Host 'App chưa chạy (không thấy calendar-callofdragons.exe). Mở Calendar Callofdragons rồi chạy lại.' -ForegroundColor Yellow
    exit 1
}

Write-Host "Đo Calendar Callofdragons trong $Seconds giây, $Interval giây/mẫu, máy $cores luồng CPU."
Write-Host 'Gợi ý: đo 2 lần, (1) đang mở cửa sổ lịch, (2) chỉ còn widget và cửa sổ lịch đã ẩn hơn 60 giây.'
Write-Host 'Đừng thao tác với app trong lúc đo nếu muốn số liệu lúc nghỉ.'

$samples = New-Object System.Collections.ArrayList
$prevCpu = @{}
$prevAt = Get-Date
$end = (Get-Date).AddSeconds($Seconds)
$n = 0
while ((Get-Date) -lt $end) {
    Start-Sleep -Milliseconds ([int]($Interval * 1000))
    $now = Get-Date
    $elapsed = ($now - $prevAt).TotalSeconds
    $prevAt = $now
    $tree = Get-AppTree
    if (-not $tree.Count) { Write-Host 'App đã thoát giữa chừng.' -ForegroundColor Yellow; break }
    $ids = @($tree | ForEach-Object { [int]$_.ProcessId })
    # Private working set = cột "Bộ nhớ" trong Task Manager
    $perf = @{}
    foreach ($row in (Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Property IDProcess, WorkingSetPrivate)) {
        $perf[[int]$row.IDProcess] = [double]$row.WorkingSetPrivate
    }
    $ws = 0.0; $priv = 0.0; $cpuSec = 0.0
    foreach ($id in $ids) {
        $p = Get-Process -Id $id -ErrorAction SilentlyContinue
        if (-not $p) { continue }
        $ws += $p.WorkingSet64
        if ($perf.ContainsKey($id)) { $priv += $perf[$id] }
        $t = $p.TotalProcessorTime.TotalSeconds
        # Tiến trình mới xuất hiện giữa chừng: chưa có mốc trước nên chưa tính CPU ở mẫu này
        if ($prevCpu.ContainsKey($id)) { $cpuSec += [Math]::Max(0, $t - $prevCpu[$id]) }
        $prevCpu[$id] = $t
    }
    $n++
    if ($n -eq 1) { continue }  # mẫu đầu chỉ để lấy mốc CPU
    $cpu = 100.0 * $cpuSec / ($elapsed * $cores)
    $row = [pscustomobject]@{
        Time        = $now.ToString('HH:mm:ss')
        Processes   = $ids.Count
        PrivateMB   = [Math]::Round($priv / 1MB, 1)
        WorkingSetMB = [Math]::Round($ws / 1MB, 1)
        CpuPercent  = [Math]::Round($cpu, 2)
    }
    [void]$samples.Add($row)
    Write-Host ("{0}  {1} tiến trình  RAM {2,7:N1} MB (private)  {3,7:N1} MB (working set)  CPU {4,5:N2}%" -f `
        $row.Time, $row.Processes, $row.PrivateMB, $row.WorkingSetMB, $row.CpuPercent)
}

if (-not $samples.Count) { exit 1 }

function Stat($name) {
    $m = $samples | Measure-Object -Property $name -Average -Maximum -Minimum
    return '{0,8:N1} tb  {1,8:N1} max  {2,8:N1} min' -f $m.Average, $m.Maximum, $m.Minimum
}
Write-Host "`n===== Tổng kết ($($samples.Count) mẫu) =====" -ForegroundColor Cyan
Write-Host ('RAM private (MB) : ' + (Stat 'PrivateMB'))
Write-Host ('Working set (MB) : ' + (Stat 'WorkingSetMB'))
Write-Host ('CPU (% toàn máy) : ' + (Stat 'CpuPercent'))

Write-Host "`nChi tiết từng tiến trình lúc kết thúc:"
$tree | ForEach-Object {
    $p = Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue
    if ($p) {
        $priv = 0.0; if ($perf.ContainsKey([int]$_.ProcessId)) { $priv = $perf[[int]$_.ProcessId] }
        [pscustomobject]@{ PID = $_.ProcessId; Name = $_.Name; PrivateMB = [Math]::Round($priv / 1MB, 1); WorkingSetMB = [Math]::Round($p.WorkingSet64 / 1MB, 1) }
    }
} | Sort-Object PrivateMB -Descending | Format-Table -AutoSize

$dir = Join-Path $PSScriptRoot 'measure-results'
New-Item -ItemType Directory -Force $dir | Out-Null
$csv = Join-Path $dir ('calendar-callofdragons-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.csv')
$samples | Export-Csv -NoTypeInformation -Encoding UTF8 $csv
Write-Host "Đã lưu: $csv"
