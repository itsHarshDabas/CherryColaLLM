# Opens the chat window and takes pictures of it, so that a window that can't
# start on Windows is caught by the tests. The test PCs have no graphics card:
# Mesa's OpenGL goes next to the exe and draws in software.
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "window.png")
$ErrorActionPreference = "Stop"
$mesa = "26.1.1"

$Exe = (Resolve-Path $Exe).Path
$dir = Split-Path $Exe
gh release download $mesa -R pal1000/mesa-dist-win -p "mesa3d-$mesa-release-msvc.7z" -O "$env:TEMP\mesa.7z" --clobber
if ($LASTEXITCODE) { exit $LASTEXITCODE }
7z e "$env:TEMP\mesa.7z" "-o$dir" x64\opengl32.dll x64\libgallium_wgl.dll -y | Out-Null
$env:GALLIUM_DRIVER = "llvmpipe"

# a chat with the characters that used to break: emoji, arrows, other scripts
$env:XDG_DATA_HOME = Join-Path $env:TEMP "check-window"
Remove-Item -Recurse -Force $env:XDG_DATA_HOME -ErrorAction SilentlyContinue
$chats = New-Item -ItemType Directory -Force "$env:XDG_DATA_HOME\cherrycola\gui-chats"
$id = [DateTimeOffset]::Now.ToUnixTimeMilliseconds() - 60000
$chat = @{ id = $id; title = "Emoji 🍒 and नमस्ते"; msgs = @(
    @{ who = "Me"; text = "Say hello 👋"; files = @() },
    @{ who = "Ai"; text = "**Hello!** 🍒 → नमस्ते, 你好, مرحبا`n`n| a | b |`n|--|--|`n| 1 | 2 |`n`n``````python`nprint(1 <= 2)`n``````"; files = @() }) }
[IO.File]::WriteAllText("$chats\$id.json", ($chat | ConvertTo-Json -Depth 5))

Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Win {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int L, T, R, B; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
}
"@
function Save-Window($path) {
    $r = New-Object Win+Rect
    [Win]::GetWindowRect($h, [ref]$r) | Out-Null
    $bmp = New-Object Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
    $bmp.Save($path, [Drawing.Imaging.ImageFormat]::Png)
    $seen = @{}
    for ($y = 40; $y -lt $bmp.Height; $y += 7) { for ($x = 8; $x -lt $bmp.Width; $x += 7) { $seen[$bmp.GetPixel($x, $y).ToArgb()] = 1 } }
    Write-Host "$path is $($bmp.Width)x$($bmp.Height) with $($seen.Count) colours"
    return $r, $seen.Count
}

function Fail($why) {
    Get-Content "$env:TEMP\gui.log" -ErrorAction SilentlyContinue | Write-Host
    throw $why
}

$p = Start-Process $Exe -PassThru -RedirectStandardError "$env:TEMP\gui.log"
# By its title: the process also has small helper windows.
foreach ($i in 1..60) {
    Start-Sleep -Milliseconds 500
    $h = [Win]::FindWindow([NullString]::Value, "CherryColaLLM")
    if ($p.HasExited -or ($h -ne 0 -and [Win]::IsWindowVisible($h))) { break }
}
if ($p.HasExited) { Fail "the window closed right away (exit code $($p.ExitCode))" }
if ($h -eq 0) { Fail "no window after 30 seconds" }
Start-Sleep -Seconds 6
[Win]::SetForegroundWindow($h) | Out-Null
$r, $n = Save-Window $Out
if ($n -lt 20) { Fail "the window is blank" }
# open the chat: the first row under "Today"
[Win]::SetCursorPos($r.L + 90, $r.T + 243) | Out-Null
Start-Sleep -Milliseconds 300
[Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
Start-Sleep -Seconds 2
Save-Window ($Out -replace "\.png$", "-chat.png") | Out-Null
$p.Refresh()
if ($p.HasExited) { Fail "the window crashed when a chat was opened (exit code $($p.ExitCode))" }
Stop-Process $p
