$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
public static class Desk {
  delegate bool Each(IntPtr hwnd, IntPtr extra);
  [StructLayout(LayoutKind.Sequential)] public struct Box { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr extra);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, Each each, IntPtr extra);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr hwnd, StringBuilder text, int size);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr hwnd, StringBuilder text, int size);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out Box box);
  [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr hwnd, uint message, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  static string Read(IntPtr hwnd, bool name) {
    var text = new StringBuilder(4096);
    if (name) GetClassNameW(hwnd, text, 4096); else GetWindowTextW(hwnd, text, 4096);
    return text.ToString();
  }
  public class Found { public IntPtr Hwnd; public string Class; public string Title; public int Left; public int Top; public int Width; public int Height; public string Text; }
  public static List<Found> All() {
    var pids = new List<uint>();
    foreach (var process in Process.GetProcessesByName("Ardia")) pids.Add((uint)process.Id);
    var found = new List<Found>();
    EnumWindows((hwnd, extra) => {
      uint pid; GetWindowThreadProcessId(hwnd, out pid);
      if (!pids.Contains(pid) || !IsWindowVisible(hwnd)) return true;
      Box box; GetWindowRect(hwnd, out box);
      var item = new Found { Hwnd = hwnd, Class = Read(hwnd, true), Title = Read(hwnd, false), Left = box.Left, Top = box.Top, Width = box.Right - box.Left, Height = box.Bottom - box.Top, Text = "" };
      if (item.Class == "#32770") EnumChildWindows(hwnd, (child, more) => { if (Read(child, true) == "Static") item.Text += Read(child, false); return true; }, IntPtr.Zero);
      found.Add(item);
      return true;
    }, IntPtr.Zero);
    return found;
  }
  public static void Dismiss(IntPtr hwnd) { EnumChildWindows(hwnd, (child, more) => { if (Read(child, true) == "Button") PostMessageW(child, 0x00F5, IntPtr.Zero, IntPtr.Zero); return true; }, IntPtr.Zero); }
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hwnd, int how);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint x, uint y, uint data, UIntPtr extra);
  public static int HideOthers() {
    var pids = new List<uint>();
    foreach (var process in Process.GetProcessesByName("Ardia")) pids.Add((uint)process.Id);
    int hidden = 0;
    EnumWindows((hwnd, extra) => {
      uint pid; GetWindowThreadProcessId(hwnd, out pid);
      string name = Read(hwnd, true);
      if (pids.Contains(pid) || !IsWindowVisible(hwnd) || name == "Progman" || name == "WorkerW" || name == "Shell_TrayWnd") return true;
      ShowWindow(hwnd, 0); hidden += 1; return true;
    }, IntPtr.Zero);
    return hidden;
  }
  public static void Park(int x, int y) { SetCursorPos(x, y); }
  public static bool ClickOk(IntPtr hwnd) {
    IntPtr button = IntPtr.Zero;
    EnumChildWindows(hwnd, (child, more) => { if (Read(child, true) == "Button") button = child; return true; }, IntPtr.Zero);
    if (button == IntPtr.Zero) return false;
    Box box; GetWindowRect(button, out box);
    SetCursorPos((box.Left + box.Right) / 2, (box.Top + box.Bottom) / 2);
    System.Threading.Thread.Sleep(700);
    mouse_event(2, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
    return true;
  }
  public static void Front(IntPtr hwnd) {
    SetWindowPos(hwnd, (IntPtr)(-1), 0, 0, 0, 0, 0x0013);
    SetWindowPos(hwnd, (IntPtr)(-2), 0, 0, 0, 0, 0x0013);
  }
}
"@
[void][Desk]::SetProcessDPIAware()
try { [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false } catch {}
[Console]::Out.WriteLine('{"ready":true}')
while ($null -ne ($line = [Console]::In.ReadLine())) {
  $word, $rest = $line -split " ", 2
  $reply = @{}
  try {
    $all = [Desk]::All()
    if ($word -eq "shot") {
      foreach ($one in $all) { if ($one.Class -ne "#32770" -and $one.Width -gt 300) { [Desk]::Front($one.Hwnd) } }
      foreach ($one in $all) { if ($one.Class -eq "#32770") { [Desk]::Front($one.Hwnd) } }
      Start-Sleep -Milliseconds 300
      $area = [System.Windows.Forms.SystemInformation]::VirtualScreen
      $image = New-Object System.Drawing.Bitmap $area.Width, $area.Height
      $canvas = [System.Drawing.Graphics]::FromImage($image)
      $canvas.CopyFromScreen($area.Left, $area.Top, 0, 0, $image.Size)
      $image.Save($rest, [System.Drawing.Imaging.ImageFormat]::Png)
      $canvas.Dispose(); $image.Dispose()
      $reply.size = "$($area.Width)x$($area.Height)"
    } elseif ($word -eq "hide-others") {
      $reply.hidden = [Desk]::HideOthers()
    } elseif ($word -eq "park") {
      $x, $y = $rest -split ","; [Desk]::Park([int]$x, [int]$y)
    } elseif ($word -eq "click-ok") {
      $reply.clicked = $false
      foreach ($one in $all) { if ($one.Class -eq "#32770") { $reply.clicked = [Desk]::ClickOk($one.Hwnd) } }
      Start-Sleep -Milliseconds 500
      $reply.stillOpen = @([Desk]::All() | Where-Object { $_.Class -eq "#32770" }).Count
    } elseif ($word -eq "dismiss") {
      $count = 0
      foreach ($one in $all) { if ($one.Class -eq "#32770") { [Desk]::Dismiss($one.Hwnd); $count += 1 } }
      Start-Sleep -Milliseconds 700
      $left = @([Desk]::All() | Where-Object { $_.Class -eq "#32770" }).Count
      $reply.dismissed = $count - $left
      $reply.stillOpen = $left
    }
    $reply.windows = @($all | ForEach-Object { @{ class = $_.Class; title = $_.Title; left = $_.Left; top = $_.Top; width = $_.Width; height = $_.Height; text = $_.Text } })
  } catch { $reply.problem = "$_" }
  [Console]::Out.WriteLine(($reply | ConvertTo-Json -Depth 5 -Compress))
}
