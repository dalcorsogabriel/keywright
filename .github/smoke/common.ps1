# Shared by the smoke tests: helpers, screenshots, synthetic input.
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path ./keywright.exe).Path
New-Item -ItemType Directory -Force shots | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int ht, bool r);
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, System.Text.StringBuilder s, int n);
  // The light along the edges of the screen: counted apart from windows.
  static bool IsGlow(IntPtr h) { var s = new System.Text.StringBuilder(64); GetClassNameW(h, s, 64); return s.ToString() == "KeywrightGlow"; }
  public static int Glow(uint pid) {
    int n = 0;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h) && IsGlow(h)) n++; return true; }, IntPtr.Zero);
    return n;
  }
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint ms, out IntPtr r);
  // What Windows does to an app at sign-out: ask, then tell, every top-level window.
  public static void EndSession(uint pid) {
    foreach (uint m in new uint[] { 0x11, 0x16 })
      EnumWindows((h, l) => { uint p; IntPtr r; GetWindowThreadProcessId(h, out p); if (p == pid) SendMessageTimeout(h, m, new IntPtr(1), IntPtr.Zero, 2, 5000, out r); return true; }, IntPtr.Zero);
  }
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint f, UIntPtr e);
  // Scan codes as a real keyboard sends them; Keywright reads those.
  public static void Key(byte vk, byte scan, bool down) { keybd_event(vk, scan, down ? 0u : 2u, UIntPtr.Zero); }
  // A release the hooks do not see as one: marked as Keywright's own.
  public static void Unseen(byte vk, byte scan) { keybd_event(vk, scan, 2u, new UIntPtr(0x4B575254)); }
  public static void Tap(byte vk, byte scan) { Key(vk, scan, true); System.Threading.Thread.Sleep(30); Key(vk, scan, false); }
  public static void Button(uint f) { mouse_event(f, 0, 0, 0, UIntPtr.Zero); }
  // Relative steps, as a hand moves the mouse.
  public static void Move(int dx, int dy, int steps) { for (int i = 0; i < steps; i++) { mouse_event(1, dx, dy, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(8); } }
  public static void Wheel(int d) { mouse_event(0x800, 0, 0, unchecked((uint)d), UIntPtr.Zero); }
  public static void Click(int x, int y) { SetCursorPos(x, y); mouse_event(2, 0, 0, 0, UIntPtr.Zero); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
  // The first visible window of a process bigger than a notice.
  public static IntPtr First(uint pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; RECT r; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h) && !IsGlow(h) && GetWindowRect(h, out r) && r.Right - r.Left > 400) { found = h; return false; } return true; }, IntPtr.Zero);
    return found;
  }
  // Pixels of a window that are frame, not content.
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out RECT r);
  public static int Frame(IntPtr h) {
    RECT w, c; if (!GetWindowRect(h, out w) || !GetClientRect(h, out c)) return -1;
    return (w.Right - w.Left - c.Right) + (w.Bottom - w.Top - c.Bottom);
  }
  public static int Visible(uint pid) {
    int n = 0;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h) && !IsGlow(h)) n++; return true; }, IntPtr.Zero);
    return n;
  }
}
"@
# The exe is a GUI-subsystem app: capture output so pwsh waits for it.
function T([string[]]$a) { $o = & $exe @a 2>&1 | Out-String; [pscustomobject]@{ code = $LASTEXITCODE; out = $o.Trim() } }
function Expect($r, $code, $what) { "> $what -> exit $($r.code)`n$($r.out)"; if ($r.code -ne $code) { throw "${what}: expected exit $code" } }
# The size of a common small laptop, when the machine allows it.
function Laptop {
  try { Set-DisplayResolution -Width 1366 -Height 768 -Force -ErrorAction Stop; Start-Sleep 2 } catch { "resolution not changed: $_" }
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; "screen: $($b.Width)x$($b.Height)"
}
$fails = [System.Collections.Generic.List[string]]::new()
function Soft($r, $code, $what) { "> $what -> exit $($r.code)`n$($r.out)"; if ($r.code -ne $code) { $fails.Add("${what}: exit $($r.code) $($r.out)") } }
function Shot($name) {
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
  $bmp.Save((Join-Path (Resolve-Path shots) "$name.png")); $g.Dispose(); $bmp.Dispose()
}
function Mem($p) { (Get-Process -Id $p.Id).PrivateMemorySize64 / 1MB }

function Up { for ($k = 0; $k -lt 40; $k++) { Start-Sleep -Milliseconds 500; if ((T 'status').code -eq 0) { return $true } }; return $false }
# Not Start-Process -Wait: that also waits for the program the installer starts.
function Finish($what, $file, $line) {
  $x = Start-Process $file $line -PassThru; $null = $x.Handle
  if (-not $x.WaitForExit(30000)) { Shot '07-stuck'; $x.Kill(); $fails.Add("$what did not finish"); return }
  "$what -> exit $($x.ExitCode)"
  if ($x.ExitCode -ne 0) { $fails.Add("$what exited with $($x.ExitCode)") }
}
function Note($line) { Write-Host $line; if ($env:GITHUB_STEP_SUMMARY) { $line >> $env:GITHUB_STEP_SUMMARY } }
$cfgDir = Join-Path $env:APPDATA 'Keywright'
$logFile = Join-Path $env:LOCALAPPDATA 'Keywright\keywright.log'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
# --- the windows by the names a screen reader gets ---
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$settings = Join-Path $cfgDir 'settings.toml'
$setTitle = 'Keywright settings'; $netTitle = 'Keywright: network'
function Win($title) { [W]::FindWindow([NullString]::Value, $title) }
# Elements by name: gone from the tree when they are not drawn.
function Named($title, $name) {
  $h = Win $title; if ($h -eq [IntPtr]::Zero) { return $null }
  $is = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::NameProperty), $name
  try { [System.Windows.Automation.AutomationElement]::FromHandle($h).FindAll([System.Windows.Automation.TreeScope]::Descendants, $is) | Where-Object { -not $_.Current.BoundingRectangle.IsEmpty } | Select-Object -Last 1 } catch { $null }
}
function Press($title, $name) {
  [void][W]::SetForegroundWindow((Win $title))
  for ($k = 0; $k -lt 10; $k++) { $e = Named $title $name; if ($e) { break }; Start-Sleep -Milliseconds 300 }
  if (-not $e) { $fails.Add("nothing is called '$name'"); return }
  $r = $e.Current.BoundingRectangle
  "click '$name' at $([int]$r.X),$([int]$r.Y) $([int]$r.Width)x$([int]$r.Height)"
  [W]::Click([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)); Start-Sleep 1
}
function Kept($pattern, $what) {
  for ($k = 0; $k -lt 12; $k++) { if ((Get-Content $settings -Raw) -match $pattern) { "ok: $what"; return }; Start-Sleep -Milliseconds 250 }
  $fails.Add($what + ': not in settings.toml')
}
function Keys($t) { [System.Windows.Forms.SendKeys]::SendWait($t); Start-Sleep -Milliseconds 700 }
function Done {
  "--- log ---"; Get-Content $logFile -ErrorAction SilentlyContinue
  $crash = Join-Path $env:LOCALAPPDATA 'Keywright\crash-report.txt'
  if (Test-Path $crash) { "--- crash report ---"; Get-Content $crash; $fails.Add('a crash report was written') }
  if ($fails.Count -gt 0) { "--- FAILURES ---"; $fails; throw "$($fails.Count) smoke check(s) failed" }
  exit 0  # the last native call may exit 3 on purpose
}
