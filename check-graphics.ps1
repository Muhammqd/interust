# Opened by check-graphics.bat. It only reads. The report goes to the desktop and is not sent anywhere.
$ErrorActionPreference = 'SilentlyContinue'
$out = New-Object System.Collections.Generic.List[string]
function Say($t) { $out.Add([string]$t) }
$since = (Get-Date).AddDays(-7)

Say "Interust graphics report, $(Get-Date -Format 'yyyy-MM-dd HH:mm')"
$cv = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
Say "Windows $($cv.DisplayVersion) build $($cv.CurrentBuild).$($cv.UBR)"
Say ''
Say '== Graphics chips and drivers'
Get-CimInstance Win32_VideoController | ForEach-Object { Say "$($_.Name) | driver $($_.DriverVersion) of $('{0:yyyy-MM-dd}' -f $_.DriverDate) | $($_.CurrentHorizontalResolution)x$($_.CurrentVerticalResolution) $($_.CurrentRefreshRate) Hz" }
Say ''
Say '== Settings (empty = normal)'
$dwm = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\Dwm'
$gd = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers'
Say "OverlayTestMode: $($dwm.OverlayTestMode)"
Say "OverlayMinFPS: $($dwm.OverlayMinFPS)"
Say "DisableOverlays: $($gd.DisableOverlays)"
Say "GPU scheduling (2 = on): $($gd.HwSchMode)"
Say "TdrLevel: $($gd.TdrLevel)  TdrDelay: $($gd.TdrDelay)"
Say "Undervolting program open: $([bool](Get-Process ThrottleStop, XTU*, MSIAfterburner))"
Say ''

function Events($title, $filter, $max) {
  Say "== $title"
  $e = @(Get-WinEvent -FilterHashtable $filter -MaxEvents 400)
  if (-not $e.Count) { Say 'none'; Say ''; return }
  Say "$($e.Count) in the last 7 days. The newest:"
  $e | Select-Object -First $max | ForEach-Object {
    $m = (($_.Message -split "`r?`n" | Where-Object { $_.Trim() } | Select-Object -First 7) -join ' / ')
    if (-not $m) { $m = ($_.Properties | ForEach-Object { $_.Value }) -join ' | ' }
    if ($env:USERNAME) { $m = $m -replace [regex]::Escape("\Users\$env:USERNAME"), '\Users\(you)' }
    Say ("{0:MM-dd HH:mm:ss} {1} {2}: {3}" -f $_.TimeCreated, $_.ProviderName, $_.Id, $m.Substring(0, [Math]::Min(420, $m.Length)))
  }
  Say ''
}
Events 'Graphics driver stopped and came back' @{ LogName = 'System'; ProviderName = 'Display'; StartTime = $since } 6
foreach ($p in 'nvlddmkm', 'igfxn', 'igfx', 'igfxnd', 'amdkmdag', 'amdwddmg') {
  if (Get-WinEvent -ListProvider $p) { Events "Driver $p" @{ LogName = 'System'; ProviderName = $p; StartTime = $since } 8 }
}
Events 'Processor and memory errors (WHEA)' @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-WHEA-Logger'; StartTime = $since } 5
Events 'Unexpected restarts' @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-Kernel-Power'; Id = 41; StartTime = $since } 4
Events 'Window manager' @{ LogName = 'Application'; ProviderName = 'Desktop Window Manager'; StartTime = $since } 6

Say '== Programs that crashed'
$crash = @(Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Application Error'; StartTime = $since } -MaxEvents 400)
if (-not $crash.Count) { Say 'none' }
$crash | ForEach-Object { "$($_.Properties[0].Value) | in $($_.Properties[3].Value) $($_.Properties[4].Value) | code $($_.Properties[6].Value)" } | Group-Object | Sort-Object Count -Descending | Select-Object -First 15 | ForEach-Object { Say "$($_.Count)x $($_.Name)" }
$crash | Where-Object { $_.Properties[0].Value -match 'dwm|interust|webview' } | Select-Object -First 8 | ForEach-Object { Say ("  {0:MM-dd HH:mm:ss} {1}" -f $_.TimeCreated, $_.Properties[0].Value) }
Say ''
Say '== Windows'' own graphics reports (LiveKernelEvent)'
$live = @(Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Windows Error Reporting'; StartTime = $since } -MaxEvents 400 | Where-Object { $_.Properties[2].Value -match 'LiveKernelEvent' })
if (-not $live.Count) { Say 'none' }
$live | Select-Object -First 8 | ForEach-Object { Say ("{0:MM-dd HH:mm:ss} code {1}" -f $_.TimeCreated, $_.Properties[5].Value) }
Say ''
foreach ($f in 'engine-log.txt', 'crash.txt') {
  $p = Join-Path $env:APPDATA "Interust\$f"
  if (Test-Path -LiteralPath $p) { Say "== Interust $f, $((Get-Item -LiteralPath $p).LastWriteTime.ToString('MM-dd HH:mm'))"; Get-Content -LiteralPath $p -Tail 12 | ForEach-Object { Say $_ }; Say '' }
}
$s = Get-Content -LiteralPath (Join-Path $env:APPDATA 'Interust\settings.json') -Raw | ConvertFrom-Json
if ($s) { Say "== Interust settings: GPU $($s.gpu), safer $($s.calm_gpu), memory limit $($s.ram_limit_mb), CPU limit $($s.cpu_limit), low memory $($s.low_memory), hard limit $($s.hard_limit), quality $($s.video_quality)" }

$to = Join-Path ([Environment]::GetFolderPath('Desktop')) 'graphics-report.txt'
[IO.File]::WriteAllLines($to, $out)
Write-Host "Done. The report is on your desktop: graphics-report.txt"
Start-Process notepad.exe -ArgumentList ('"' + $to + '"')
