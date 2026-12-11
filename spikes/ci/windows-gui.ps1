# Spike T009/T013 on a Windows runner: dump the UI Automation tree of the probe window,
# inject Ctrl+Shift+<physical key> under US / French (AZERTY) / German (QWERTZ) layouts,
# flip the app light/dark setting and time GPUI's reaction, take screenshots.
param([string]$Bin = "target\debug", [string]$Out = "spike-out")
$ErrorActionPreference = "Continue"
New-Item -ItemType Directory -Force $Out | Out-Null
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll")] public static extern IntPtr LoadKeyboardLayout(string id, uint flags);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll", CharSet=CharSet.Auto)] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, string l, uint f, uint t, out IntPtr r);
  // Press Ctrl+Shift+<scan code> using scan codes only, so the active layout decides the key.
  public static void CtrlShiftScan(byte scan) {
    const uint SCAN = 0x0008, UP = 0x0002;
    keybd_event(0, 0x1D, SCAN, UIntPtr.Zero); keybd_event(0, 0x2A, SCAN, UIntPtr.Zero);
    keybd_event(0, scan, SCAN, UIntPtr.Zero); keybd_event(0, scan, SCAN|UP, UIntPtr.Zero);
    keybd_event(0, 0x2A, SCAN|UP, UIntPtr.Zero); keybd_event(0, 0x1D, SCAN|UP, UIntPtr.Zero);
  }
}
"@

function Shot($name) {
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
  $bmp.Save("$Out\$name.png"); $g.Dispose(); $bmp.Dispose()
}

function Dump($el, $depth) {
  $c = $el.Current
  $extra = ""
  try { $t = $el.GetCurrentPattern([System.Windows.Automation.TablePattern]::Pattern)
        $hdr = ($t.Current.GetColumnHeaders() | ForEach-Object { $_.Current.Name }) -join ","
        $extra = " rows=$($t.Current.RowCount) cols=$($t.Current.ColumnCount) headers=$hdr" } catch {}
  try { $g = $el.GetCurrentPattern([System.Windows.Automation.GridPattern]::Pattern); $extra += " grid=$($g.Current.RowCount)x$($g.Current.ColumnCount)" } catch {}
  try { $gi = $el.GetCurrentPattern([System.Windows.Automation.GridItemPattern]::Pattern); $extra += " cell=$($gi.Current.Row),$($gi.Current.Column)" } catch {}
  "SPIKE uia " + ("  " * $depth) + "$($c.ControlType.ProgrammaticName) name='$($c.Name)' class='$($c.ClassName)' focusable=$($c.IsKeyboardFocusable)$extra"
  $w = [System.Windows.Automation.TreeWalker]::ControlViewWalker
  $ch = $w.GetFirstChild($el)
  while ($ch -ne $null) { Dump $ch ($depth + 1); $ch = $w.GetNextSibling($ch) }
}

function FindWindow() {
  $root = [System.Windows.Automation.AutomationElement]::RootElement
  $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, "Rooty Spike")
  for ($i = 0; $i -lt 30; $i++) {
    $w = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
    if ($w) { return $w }
    Start-Sleep -Milliseconds 500
  }
  return $null
}

$personalize = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
New-Item -Force $personalize | Out-Null
Set-ItemProperty $personalize AppsUseLightTheme 1 -Type DWord

foreach ($scale in 1, 2) {
  $env:SPIKE_SECONDS = "25"; $env:SPIKE_SCALE = "$scale"
  $p = Start-Process -PassThru -FilePath "$Bin\ui_probe.exe" -RedirectStandardOutput "$Out\ui-windows-x$scale.log" -RedirectStandardError "$Out\ui-windows-x$scale.err"
  Start-Sleep 4
  $win = FindWindow
  if (-not $win) { "SPIKE uia window_not_found"; continue }
  Start-Sleep 2   # let the live region notice fire (t=2 s)
  Dump $win 0 | Tee-Object "$Out\uia-x$scale.log"
  Shot "screen-windows-x$scale"
  if ($scale -eq 1) {
    $h = [IntPtr]$win.Current.NativeWindowHandle
    foreach ($kl in @(@("us", "00000409"), @("fr", "0000040C"), @("de", "00000407"))) {
      $hkl = [W]::LoadKeyboardLayout($kl[1], 1)
      [W]::PostMessage($h, 0x0050, [IntPtr]::Zero, $hkl) | Out-Null   # WM_INPUTLANGCHANGEREQUEST
      [W]::SetForegroundWindow($h) | Out-Null
      Start-Sleep -Milliseconds 400
      "SPIKE ui layout=$($kl[0])" | Add-Content "$Out\keys-windows.log"
      foreach ($scan in 0x02, 0x10, 0x15, 0x33) {   # 1, Q/A, Y/Z, comma
        "SPIKE ui inject layout=$($kl[0]) scan=$scan" | Add-Content "$Out\keys-windows.log"
        [W]::CtrlShiftScan([byte]$scan); Start-Sleep -Milliseconds 300
      }
    }
    # Appearance: switch apps to dark and broadcast the change; GPUI should log it.
    $t0 = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    Set-ItemProperty $personalize AppsUseLightTheme 0 -Type DWord
    $r = [IntPtr]::Zero
    [W]::SendMessageTimeout([IntPtr]0xffff, 0x001A, [IntPtr]::Zero, "ImmersiveColorSet", 2, 2000, [ref]$r) | Out-Null
    "SPIKE ui dark_mode_set_epoch_ms=$t0" | Add-Content "$Out\keys-windows.log"
    Start-Sleep 2
    Shot "screen-windows-dark"
    # High contrast and accent are read by Rooty's own module; record the OS values here.
    $hc = (Get-ItemProperty "HKCU:\Control Panel\Accessibility\HighContrast" -ErrorAction SilentlyContinue).Flags
    $accent = (Get-ItemProperty "HKCU:\Software\Microsoft\Windows\DWM" -ErrorAction SilentlyContinue).AccentColor
    "SPIKE ui os_high_contrast_flags=$hc os_accent=$accent" | Add-Content "$Out\keys-windows.log"
    Set-ItemProperty $personalize AppsUseLightTheme 1 -Type DWord
  }
  $p.WaitForExit(30000) | Out-Null
}
Get-Content "$Out\keys-windows.log"
Select-String -Path "$Out\ui-windows-x1.log" -Pattern "SPIKE ui" | ForEach-Object { $_.Line }
