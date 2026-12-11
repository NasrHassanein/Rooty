# Spike T012 on a Windows runner: notification-area icon and rooty:// registered per user
# under HKCU\Software\Classes (no admin), launched via the shell.
param([string]$Bin = "target\debug", [string]$Out = "spike-out")
New-Item -ItemType Directory -Force $Out | Out-Null
$log = Join-Path ([IO.Path]::GetTempPath()) "rooty-spike-links.log"; Remove-Item $log -ErrorAction SilentlyContinue
$exe = (Resolve-Path "$Bin\tray_probe.exe").Path
$key = "HKCU:\Software\Classes\rooty"
New-Item -Force "$key\shell\open\command" | Out-Null
Set-ItemProperty $key "(default)" "URL:Rooty link"; Set-ItemProperty $key "URL Protocol" ""
Set-ItemProperty "$key\shell\open\command" "(default)" "`"$exe`" `"%1`""
$env:SPIKE_SECONDS = "6"
Start-Process "rooty://open/web1?tab=new"
Start-Sleep 3
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
[System.Drawing.Graphics]::FromImage($bmp).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
$bmp.Save("$Out\screen-windows-tray.png")
Start-Sleep 6
Get-Content $log -ErrorAction SilentlyContinue | Tee-Object "$Out\links-windows.log"
