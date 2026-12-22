param([Parameter(Mandatory = $true)][string]$Verb, [string]$Value = "")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class FilmDesktop {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc, IntPtr lparam);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hwnd, int x, int y, int w, int h, bool repaint);
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, uint flags, IntPtr extra);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint flags, int x, int y, uint data, IntPtr extra);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string kind, string title);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr hwnd, uint message, IntPtr w, IntPtr l);
  static void Wait(int ms) { System.Threading.Thread.Sleep(ms); }
  public static string Front(IntPtr hwnd) {
    keybd_event(0x12, 0, 0, IntPtr.Zero); SetForegroundWindow(hwnd); keybd_event(0x12, 0, 2, IntPtr.Zero); Wait(300);
    if (GetForegroundWindow() == hwnd) return "front";
    RECT r; GetWindowRect(hwnd, out r); SetCursorPos((r.Left + r.Right) / 2, r.Top + 5); Wait(100);
    mouse_event(2, 0, 0, 0, IntPtr.Zero); mouse_event(4, 0, 0, 0, IntPtr.Zero); Wait(300);
    return GetForegroundWindow() == hwnd ? "front after a click" : "NOT in front";
  }
  public static void Chord(byte[] keys) {
    foreach (var k in keys) { keybd_event(k, 0, 0, IntPtr.Zero); Wait(40); }
    for (int n = keys.Length - 1; n >= 0; n--) { keybd_event(keys[n], 0, 2, IntPtr.Zero); Wait(40); }
  }
  public static void Dismiss(string title) { var found = FindWindow(null, title); if (found != IntPtr.Zero) PostMessage(found, 0x10, IntPtr.Zero, IntPtr.Zero); }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int max);
  public static List<string> Shown(HashSet<uint> owners) {
    var rows = new List<string>();
    EnumWindows((h, _) => {
      uint owner; GetWindowThreadProcessId(h, out owner);
      RECT r; GetWindowRect(h, out r);
      if (owners.Contains(owner) && IsWindowVisible(h) && r.Right - r.Left > 200 && r.Bottom - r.Top > 200) {
        var text = new StringBuilder(300); GetWindowText(h, text, 300);
        if (!text.ToString().EndsWith(" - Ardia")) rows.Add(h.ToInt64() + "\t" + text);
      }
      return true;
    }, IntPtr.Zero);
    return rows;
  }
}
"@
switch ($Verb) {
  "list" {
    $owners = [System.Collections.Generic.HashSet[uint32]]::new()
    Get-Process -Name Ardia -ErrorAction SilentlyContinue | ForEach-Object { [void]$owners.Add([uint32]$_.Id) }
    [FilmDesktop]::Shown($owners)
  }
  "keys" { [FilmDesktop]::Chord([byte[]]($Value -split "," | ForEach-Object { [byte]$_ })) }
  "dismiss" { [FilmDesktop]::Dismiss($Value) }
  "place" {
    $n = $Value -split "," | ForEach-Object { [int64]$_ }
    [void][FilmDesktop]::MoveWindow([IntPtr]$n[0], [int]$n[1], [int]$n[2], [int]$n[3], [int]$n[4], $true)
  }
  "front" { [FilmDesktop]::Front([IntPtr][int64]$Value) }
  "shot" {
    $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bitmap = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.CopyFromScreen(0, 0, 0, 0, $bitmap.Size)
    $graphics.Dispose()
    $bitmap.Save($Value)
    $bitmap.Dispose()
  }
  default { throw "no verb called $Verb" }
}
