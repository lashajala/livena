# Uses Livena the way a person does, on a Windows desktop with nobody at it (GitHub Actions), and takes pictures.
# cable.ps1 first: a virtual cable carries what the computer "plays" to its "microphone", so one speech file serves for everything.
param([string]$Out = "target/tried")
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Start-Transcript "$Out\log.txt" | Out-Null

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices; using System.Collections.Generic;
public static class Desk {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out R r);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr w, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
  delegate bool Each(IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  public static string Title(IntPtr w) { var s = new StringBuilder(200); GetWindowText(w, s, 200); return s.ToString(); }
  // "x y width height" of each visible window of a process.
  public static List<string> Windows(int pid) {
    var l = new List<string>();
    EnumWindows((w, _) => { uint p; GetWindowThreadProcessId(w, out p); R r;
      if (p == pid && IsWindowVisible(w) && GetWindowRect(w, out r) && r.Rt - r.L > 50) l.Add(r.L + " " + r.T + " " + (r.Rt - r.L) + " " + (r.B - r.T));
      return true; }, IntPtr.Zero);
    return l;
  }
}
"@
[Desk]::SetProcessDPIAware() | Out-Null
$script:failed = @()
function Check($name, $ok, $detail = "") { if ($ok) { "ok    $name  $detail" } else { "FAIL  $name  $detail"; $script:failed += $name } }
function Picture($name) {
  $s = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $b = New-Object System.Drawing.Bitmap $s.Width, $s.Height
  $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($s.Location, [System.Drawing.Point]::Empty, $s.Size)
  $b.Save("$Out\$name.png"); $g.Dispose(); $b.Dispose()
}
# How many dark dots there are in a part of a picture: words, on the light page.
function Dark($name, $x, $y, $w, $h) {
  $b = [System.Drawing.Bitmap]::FromFile("$Out\$name.png"); $n = 0
  foreach ($i in $x..($x + $w - 1)) { foreach ($j in $y..($y + $h - 1)) { if ($b.GetPixel($i, $j).GetBrightness() -lt 0.3) { $n++ } } }
  $b.Dispose(); $n
}
function Key([byte]$k, [bool]$down, [bool]$extended = $false) { [Desk]::keybd_event($k, 0, [uint32](($down ? 0 : 2) + ($extended ? 1 : 0)), [UIntPtr]::Zero) }
function Combo([byte]$a, [byte]$b) { Key $a $true; Key $b $true; Key $b $false; Key $a $false; Start-Sleep -Milliseconds 300 }
function Click($x, $y) { [Desk]::SetCursorPos($x, $y) | Out-Null; Start-Sleep -Milliseconds 150; [Desk]::mouse_event(2,0,0,0,[UIntPtr]::Zero); [Desk]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 400 }
function Window($width) { foreach ($w in [Desk]::Windows($livena.Id)) { $r = [int[]]$w.Split(' '); if ([math]::Abs($r[2] - $width) -le 24) { return $r } } }

Get-PnpDevice -Class AudioEndpoint -ErrorAction SilentlyContinue | Format-Table Status, FriendlyName | Out-String
# The person at the desk has allowed the microphone.
$mic = "HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone"
foreach ($k in $mic, "$mic\NonPackaged") { New-Item -Force $k | Out-Null; Set-ItemProperty $k Value Allow }

# 16 kHz mono speech as a sound file
$pcm = [IO.File]::ReadAllBytes((Resolve-Path "../app/src/test/resources/jfk.pcm"))
$wav = "$env:TEMP\speech.wav"
$f = [IO.BinaryWriter][IO.File]::Create($wav)
$f.Write([Text.Encoding]::ASCII.GetBytes("RIFF")); $f.Write([int](36 + $pcm.Length)); $f.Write([Text.Encoding]::ASCII.GetBytes("WAVEfmt "))
$f.Write([int]16); $f.Write([int16]1); $f.Write([int16]1); $f.Write([int]16000); $f.Write([int]32000); $f.Write([int16]2); $f.Write([int16]16)
$f.Write([Text.Encoding]::ASCII.GetBytes("data")); $f.Write([int]$pcm.Length); $f.Write($pcm); $f.Close()
$player = New-Object System.Media.SoundPlayer $wav

"--- parts"
$keys = & target/release/examples/check.exe keys; $keys
Check "keys" (-not ($keys -match "FAIL"))
Picture "0-after-keys"
$player.Play(); & target/release/examples/check.exe sound; $player.Stop()

"--- install and start"
Start-Process target/Livena-Setup.exe -ArgumentList /S -Wait
$exe = "$env:LOCALAPPDATA\Programs\Livena\Livena.exe"
Check "installed" (Test-Path $exe)
$livena = Start-Process $exe -PassThru
# The very first start prepares WebView2, which takes a while.
foreach ($i in 1..40) { Start-Sleep 1; $m = Window 720; if ($m -or $livena.HasExited) { break } }
"window after $i s"; Start-Sleep 3
Check "running" (-not $livena.HasExited)
Check "main window" ($null -ne $m) "$m"
Picture "1-start"
$dots = Dark "1-start" ($m[0] + 258) ($m[1] + 65) 90 30
Check "words on the first page" ($dots -gt 100) "$dots dark dots"
$second = Start-Process $exe -PassThru; Start-Sleep 2
Check "a second start ends by itself" $second.HasExited
"memory: {0:N0} MB" -f ((Get-Process Livena).WorkingSet64 / 1MB)

"--- Listen"
Click ($m[0] + 460) ($m[1] + 300)
Start-Sleep 2
Picture "2-listen-ready"
$c = Window 456
Check "card" ($null -ne $c) "$c"
$player.Play(); Start-Sleep 7
Picture "3-listen-live"
Start-Sleep 8
Picture "4-listen-final"
$c = Window 456
Check "card grew with its text" ($c[3] -gt 100) "$c"
Set-Clipboard "nothing"
Click ($c[0] + 295) ($c[1] + 41)   # Copy
$text = Get-Clipboard -Raw
Check "listened text" ($text -match "country") $text
# drag it
[Desk]::SetCursorPos($c[0] + 100, $c[1] + 12) | Out-Null; [Desk]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 200
foreach ($i in 1..10) { [Desk]::SetCursorPos($c[0] + 100 - 20 * $i, $c[1] + 12 - 15 * $i) | Out-Null; Start-Sleep -Milliseconds 30 }
[Desk]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 400
$d = Window 456
Check "dragged" (($c[0] - $d[0]) -gt 100) "$c -> $d"
# resize it by a corner, then by a side, then back to the height of its text
function Drag($x, $y, $dx, $dy) {
  [Desk]::SetCursorPos($x, $y) | Out-Null; Start-Sleep -Milliseconds 200; [Desk]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 200
  foreach ($i in 1..10) { [Desk]::SetCursorPos($x + $dx * $i / 10, $y + $dy * $i / 10) | Out-Null; Start-Sleep -Milliseconds 30 }
  Start-Sleep -Milliseconds 200; [Desk]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 500
}
Drag ($d[0] + 4) ($d[1] + 4) (-150) (-120)
$e = Window ($d[2] + 150)
Check "bigger by its corner" ($e -and [math]::Abs($e[3] - $d[3] - 120) -le 12) "$d -> $e"
Picture "4b-bigger"
Drag ($e[0] + $e[2] - 3) ($e[1] + 100) 60 0
$g = Window ($e[2] + 60)
Check "wider by its side" ($g -and $g[3] -eq $e[3]) "$e -> $g"
Click ($g[0] + $g[2] - 73) ($g[1] + 41)   # as tall as its text again
$h = Window $g[2]
Check "back to its text" ($h[3] -lt $g[3]) "$h"
Click ($h[0] + $h[2] - 117) ($h[1] + 41)   # Clear
Start-Sleep 1
$e = Window $g[2]
Check "cleared" ($e[3] -lt 100) "$e"
Click ($e[0] + $e[2] - 29) ($e[1] + 41)   # Stop
Check "card gone" ($null -eq (Window $g[2]))

"--- Voice typing"
$notes = "$env:TEMP\notes.txt"; Set-Content $notes ""
$pad = Start-Process notepad $notes -PassThru; Start-Sleep 4
[Desk]::SetForegroundWindow($pad.MainWindowHandle) | Out-Null; Start-Sleep 1
$front = [Desk]::GetForegroundWindow()
"in front: " + [Desk]::Title($front)
$ready = [Desk]::Title($front) -match "notes"
Check "Notepad in front" $ready
if (-not $ready) { Picture "5-no-notepad"; Stop-Transcript | Out-Null; exit 1 }   # Ctrl + C into the console would end the run
Key 0xA2 $true; Start-Sleep -Milliseconds 900
$b = Window 560
Check "bar" ($null -ne $b) "$b"
Check "the bar leaves the keyboard alone" ([Desk]::GetForegroundWindow() -eq $front)
$player.Play(); Start-Sleep 6
Picture "5-typing"
Start-Sleep 6
Key 0xA2 $false
Start-Sleep 5
Picture "6-typed"
Check "bar gone" ($null -eq (Window 560))
Set-Clipboard "nothing"
Combo 0x11 0x41; Combo 0x11 0x43
$text = Get-Clipboard -Raw
Check "typed text" ($text -match "country") $text
# Ctrl still works in shortcuts
Set-Clipboard "nothing"
Key 0xA2 $true; Key 0x43 $true; Key 0x43 $false; Start-Sleep -Milliseconds 600
Check "left Ctrl + C copies" ((Get-Clipboard -Raw) -match "country")
Check "and starts nothing" ($null -eq (Window 560))
Key 0xA2 $false
# Silence
Key 0xA2 $true; Start-Sleep 1; Key 0xA2 $false; Start-Sleep -Milliseconds 700
Picture "7-nothing-said"
Start-Sleep 3
Stop-Process $pad -Force -ErrorAction SilentlyContinue

"--- Dictate, in Georgian"
Start-Process $exe; Start-Sleep 2
$m = Window 720
Click ($m[0] + 100) ($m[1] + 144)
Click ($m[0] + 525) ($m[1] + 24)
Click ($m[0] + 460) ($m[1] + 440)
$player.Play(); Start-Sleep 6
Picture "8-dictating"
Start-Sleep 6
Click ($m[0] + 460) ($m[1] + 440); Start-Sleep 3
Set-Clipboard "nothing"
Click ($m[0] + 280) ($m[1] + 455)
Picture "9-dictated"
$text = Get-Clipboard -Raw
Check "dictated text" ($text -match "country") $text
Click ($m[0] + 100) ($m[1] + 202); Picture "10-voice-typing-page"
# Change key, with Livena's own window in front
function Saved { (Get-Content "$env:APPDATA\ge.livena.desktop\settings.json" -Raw | ConvertFrom-Json).key }
Click ($m[0] + 352) ($m[1] + 440); Key 0xA1 $true; Start-Sleep -Milliseconds 800; Picture "11-picked"; Key 0xA1 $false; Start-Sleep -Milliseconds 400
Check "choose right Shift" ((Saved) -eq 0xA1) (Saved)
Check "choosing does not start it" ($null -eq (Window 560))
Click ($m[0] + 352) ($m[1] + 440); Key 0x57 $true; Key 0x57 $false; Start-Sleep -Milliseconds 400; Picture "12-refused"
Check "a letter is refused" ((Saved) -eq 0xA1) (Saved)
Key 0xA2 $true; Start-Sleep 1; Key 0xA2 $false
Check "left Ctrl is free again" ($null -eq (Window 560))
# Combinations
Click ($m[0] + 352) ($m[1] + 440); Key 0xA2 $true; Start-Sleep -Milliseconds 300; Key 0x58 $true; Start-Sleep -Milliseconds 700; Key 0x58 $false; Key 0xA2 $false; Start-Sleep -Milliseconds 400
Check "choose Ctrl + X" ((Saved) -eq 0x10058) (Saved)
Click ($m[0] + 352) ($m[1] + 440); Picture "13-choosing"; Key 0xA4 $true; Start-Sleep -Milliseconds 300; Key 0x58 $true; Start-Sleep -Milliseconds 700; Key 0x58 $false; Key 0xA4 $false; Start-Sleep -Milliseconds 400
Check "choose Alt + X" ((Saved) -eq 0x20058) (Saved)
Check "choosing a combination does not start it" ($null -eq (Window 560))
Picture "14-combination"
Set-Content $notes ""
$pad = Start-Process notepad $notes -PassThru; Start-Sleep 4
[Desk]::SetForegroundWindow($pad.MainWindowHandle) | Out-Null; Start-Sleep 1
if ([Desk]::Title([Desk]::GetForegroundWindow()) -match "notes") {
  Key 0xA4 $true; Key 0x58 $true; Start-Sleep -Milliseconds 900
  Check "bar with Alt + X" ($null -ne (Window 560))
  $player.Play(); Start-Sleep 12
  Picture "15-alt-x"
  Key 0xA4 $false; Start-Sleep -Milliseconds 300; Key 0x58 $false; Start-Sleep 5
  Check "bar gone after Alt + X" ($null -eq (Window 560))
  Set-Clipboard "nothing"; Combo 0x11 0x41; Combo 0x11 0x43
  $text = Get-Clipboard -Raw
  Check "typed with Alt + X" ($text -match "country" -and $text -match "^And") $text
  Picture "16-alt-x-typed"
  # As Ctrl + X: a short press still cuts
  Start-Process $exe; Start-Sleep 2
  Click ($m[0] + 352) ($m[1] + 440); Combo 0xA2 0x58
  Check "choose Ctrl + X again" ((Saved) -eq 0x10058) (Saved)
  [Desk]::SetForegroundWindow($pad.MainWindowHandle) | Out-Null; Start-Sleep 1
  Set-Clipboard "nothing"; Combo 0x11 0x41; Combo 0xA2 0x58; Start-Sleep 1
  Check "a short Ctrl + X cuts" ((Get-Clipboard -Raw) -match "country") (Get-Clipboard -Raw)
  Set-Clipboard "nothing"; Combo 0x11 0x41; Combo 0x11 0x43
  Check "and nothing is left" ("$(Get-Clipboard -Raw)".Trim() -eq "nothing") (Get-Clipboard -Raw)
  # the same when Ctrl is let go first
  Set-Clipboard "country"; Combo 0x11 0x56
  Set-Clipboard "nothing"; Combo 0x11 0x41; Key 0xA2 $true; Key 0x58 $true; Start-Sleep -Milliseconds 60; Key 0xA2 $false; Key 0x58 $false; Start-Sleep 1
  Check "and with Ctrl let go first" ((Get-Clipboard -Raw) -match "country")
  Set-Clipboard "nothing"; Combo 0x11 0x41; Combo 0x11 0x43
  Check "and nothing is left then" ("$(Get-Clipboard -Raw)".Trim() -eq "nothing") (Get-Clipboard -Raw)
} else { Check "Notepad in front again" $false }
Stop-Process $pad -Force -ErrorAction SilentlyContinue
Start-Process $exe; Start-Sleep 2
Click ($m[0] + 698) ($m[1] + 24); Start-Sleep 1
Check "closing hides the window" (($null -eq (Window 720)) -and -not $livena.HasExited)
Get-Content "$env:APPDATA\ge.livena.desktop\settings.json"

"--- uninstall"
Start-Process "$env:LOCALAPPDATA\Programs\Livena\Uninstall.exe" -ArgumentList /S -Wait; Start-Sleep 4
Check "uninstalled" (-not (Test-Path $exe))
Stop-Transcript | Out-Null
if ($failed.Count) { "failed: " + ($failed -join ", "); exit 1 }
