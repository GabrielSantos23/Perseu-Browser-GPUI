# Puts an update in place once the browser is gone, with a small window that says so (updates.rs `apply_on_quit`, which
# gives it all it needs in PERSEUS_UPDATE_*), then opens the browser again if that was asked, or tried meanwhile.
$u = @{}
Get-ChildItem Env:PERSEUS_UPDATE_* | ForEach-Object { $u[$_.Name.Substring(15)] = $_.Value; Remove-Item ('Env:' + $_.Name) }
Start-Transcript -Path (Join-Path $u.ROOT 'update.log') -Force
# The browser's own handle, passed on: while it's open, a copy that's started leaves at once (updates.rs `busy`), as it
# would lock the files.
$busy = New-Object Microsoft.Win32.SafeHandles.SafeWaitHandle([IntPtr][long]$u.LOCK, $true)
$open = Join-Path $u.ROOT 'open'
$exe = Join-Path $u.TO 'perseus.exe'

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$form = New-Object Windows.Forms.Form -Property @{ Text = ''; ControlBox = $false; FormBorderStyle = 'FixedDialog'; StartPosition = 'CenterScreen'
  ClientSize = New-Object Drawing.Size(320, 80); TopMost = $true; Font = New-Object Drawing.Font('Segoe UI', 9); AccessibleName = $u.TITLE }
$icon = New-Object Windows.Forms.PictureBox -Property @{ Left = 20; Top = 24; Width = 32; Height = 32; SizeMode = 'Zoom' }
try { $icon.Image = [Drawing.Icon]::ExtractAssociatedIcon((Join-Path $u.FROM 'perseus.exe')).ToBitmap() } catch {}
$title = New-Object Windows.Forms.Label -Property @{ Left = 68; Top = 20; Width = 240; Height = 18; Text = $u.TITLE }
$text = New-Object Windows.Forms.Label -Property @{ Left = 68; Top = 42; Width = 240; Height = 32; Text = $u.TEXT }
$form.Controls.AddRange(@($icon, $title, $text))
$form.Show()
function Wait-Moment { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 100 }
function Get-Left { @(Get-Process perseus* -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($u.TO + '\', 'OrdinalIgnoreCase') }) }
function Copy-Files($what) {
  $p = Start-Process robocopy.exe -ArgumentList ('"{0}" "{1}" {2} /R:10 /W:1 /NP /NFL /NDL' -f $u.FROM, $u.TO, $what) -WindowStyle Hidden -PassThru
  $null = $p.Handle # kept, or the exit code is lost
  while (-not $p.HasExited) { Wait-Moment }
  Write-Host "robocopy $what : $($p.ExitCode)"
  return $p.ExitCode -lt 8
}

$from = Get-Date
$clear = $true
while (($left = Get-Left).Count) {
  $waited = ((Get-Date) - $from).TotalSeconds
  # Another profile's window is in use: it's the person's to close.
  $used = @($left | Where-Object { $_.Id -ne [int]$u.PID -and $_.MainWindowHandle -ne 0 }).Count
  if ($used) { $text.Text = $u.OTHER; if ($waited -gt 120) { $clear = $false; break } }
  elseif ($waited -gt 15) { Write-Host "stopping $($left.Id)"; $left | Stop-Process -Force -ErrorAction SilentlyContinue }
  Wait-Moment
}
$text.Text = $u.TEXT
# The library last: it has the version, so a copy cut short is still an old one, and is done again.
$done = $clear -and (Copy-Files '/E /XF perseus.dll') -and (Copy-Files 'perseus.dll')
Write-Host "done: $done"
if ($done) { Get-ChildItem $u.ROOT -Directory | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue }
else { $text.Text = $u.FAILED; $until = (Get-Date).AddSeconds(5); while ((Get-Date) -lt $until) { Wait-Moment } }
$busy.Dispose()
$form.Close()
if ($u.START -eq '1' -or (Test-Path $open)) { Remove-Item $open -ErrorAction SilentlyContinue; Start-Process $exe }
