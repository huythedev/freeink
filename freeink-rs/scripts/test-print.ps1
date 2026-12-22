# Print from the real print window of Windows 11: open it, cancel, open it again, look for the
# preview, press Print and count the pages.
#   powershell -File freeink-rs/scripts/test-print.ps1 <FreeInk program> <folder for the pictures and the PDF>
# It presses keys, answers the first questions of Windows and adds a printer: use a disposable computer.
param([string]$Program, [string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
$Program = (Resolve-Path $Program).Path
$Out = (New-Item -ItemType Directory -Force $Out).FullName
$name = [IO.Path]::GetFileNameWithoutExtension($Program)
$pdf = 'C:\Users\Public\printed.pdf'

# Everything here runs as administrator, and the print window turns such a program away.
Add-Type -TypeDefinition @'
using System; using System.ComponentModel; using System.Runtime.InteropServices; using System.Security.Principal;
public static class Desk {
  [StructLayout(LayoutKind.Sequential)] struct Startup { public int size; IntPtr a, b, c; int x, y, w, h, cx, cy, fill, flags; short show, d; IntPtr e, i, o, r; }
  [StructLayout(LayoutKind.Sequential)] struct Started { public IntPtr process, thread; public int pid, tid; }
  [DllImport("user32")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32")] static extern void mouse_event(int flags, int x, int y, int data, int extra);
  [DllImport("kernel32")] static extern IntPtr GetCurrentProcess();
  [DllImport("advapi32", SetLastError = true)] static extern bool OpenProcessToken(IntPtr process, uint access, out IntPtr token);
  [DllImport("advapi32", SetLastError = true)] static extern bool CreateRestrictedToken(IntPtr token, uint flags, uint n, IntPtr a, uint m, IntPtr b, uint k, IntPtr c, out IntPtr result);
  [DllImport("advapi32", SetLastError = true)] static extern bool SetTokenInformation(IntPtr token, int kind, IntPtr data, int size);
  [DllImport("advapi32", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool ConvertStringSidToSid(string text, out IntPtr sid);
  [DllImport("advapi32", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool ConvertStringSecurityDescriptorToSecurityDescriptor(string text, uint revision, out IntPtr descriptor, IntPtr size);
  [DllImport("advapi32", SetLastError = true)] static extern bool GetSecurityDescriptorDacl(IntPtr descriptor, out bool present, out IntPtr acl, out bool standard);
  [DllImport("advapi32", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool CreateProcessAsUser(IntPtr token, string program, System.Text.StringBuilder command, IntPtr a, IntPtr b, bool inherit, uint flags, IntPtr variables, string folder, ref Startup startup, out Started started);
  static void Ok(bool ok) { if (!ok) throw new Win32Exception(); }
  public static void Click(int x, int y) { SetCursorPos(x, y); mouse_event(2, 0, 0, 0, 0); mouse_event(4, 0, 0, 0, 0); }
  public static void StartAsNormalUser(string command) {
    IntPtr own, token, sid, descriptor, acl; bool present, standard; Started started;
    IntPtr data = Marshal.AllocHGlobal(16);
    string user = WindowsIdentity.GetCurrent().User.Value;
    Ok(OpenProcessToken(GetCurrentProcess(), 0xF01FF, out own));
    Ok(CreateRestrictedToken(own, 4 /* LUA_TOKEN */, 0, IntPtr.Zero, 0, IntPtr.Zero, 0, IntPtr.Zero, out token));
    Ok(ConvertStringSidToSid(user, out sid)); Marshal.WriteIntPtr(data, sid);
    Ok(SetTokenInformation(token, 4 /* owner */, data, 8));
    Ok(ConvertStringSecurityDescriptorToSecurityDescriptor("D:(A;;GA;;;SY)(A;;GA;;;" + user + ")", 1, out descriptor, IntPtr.Zero));
    Ok(GetSecurityDescriptorDacl(descriptor, out present, out acl, out standard)); Marshal.WriteIntPtr(data, acl);
    Ok(SetTokenInformation(token, 6 /* default DACL */, data, 8));
    Ok(ConvertStringSidToSid("S-1-16-8192", out sid)); Marshal.WriteIntPtr(data, sid); Marshal.WriteInt32(data, 8, 0x20);
    Ok(SetTokenInformation(token, 25 /* integrity: medium */, data, 16));
    var startup = new Startup(); startup.size = Marshal.SizeOf(startup);
    Ok(CreateProcessAsUser(token, null, new System.Text.StringBuilder(command), IntPtr.Zero, IntPtr.Zero, false, 0, IntPtr.Zero, null, ref startup, out started));
  }
}
'@
function Screen {
  $s = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $b = New-Object System.Drawing.Bitmap $s.Width, $s.Height
  [System.Drawing.Graphics]::FromImage($b).CopyFromScreen($s.Location, [System.Drawing.Point]::Empty, $s.Size)
  $b
}
function Picture($name) { (Screen).Save("$Out\$name.png") }
function Keys($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys) }
function Until($what, $check, $seconds = 60) {
  for ($end = (Get-Date).AddSeconds($seconds); (Get-Date) -lt $end; Start-Sleep -Milliseconds 500) {
    $value = & $check
    if ($value) { return $value }
  }
  Picture 'timeout'
  throw "Timed out: $what"
}
$all = [System.Windows.Automation.Condition]::TrueCondition
$root = [System.Windows.Automation.AutomationElement]::RootElement
function Window($check) { $root.FindAll('Children', $all) | Where-Object $check | Select-Object -First 1 }
# The app fills the screen, and a print window opens over the same place.
function Front { [Desk]::Click(500, 10); Start-Sleep 1 }
function Print-Window { Window { $_.Current.Name -eq 'Print test - Print' } }
# Another window may take the keys, such as the one that offers to install Linux. On a slow computer
# the first print window stays empty, so close it and print again as the app says.
function Open-Print-Window($what) {
  Until $what {
    Front; Keys '{ESC}'; Front; Keys '^p'
    foreach ($n in 1..16) { Start-Sleep -Milliseconds 500; $window = Print-Window; if ($window) { return $window } }
    if (Window { $_.Current.Name -eq 'Print' }) { throw 'The old print dialog opened' }
  } 90
}

# The first start of Windows covers everything with questions, then with the start menu.
foreach ($n in 1..12) {
  if (-not (Window { $_.Current.ClassName -eq 'Shell_OOBEProxy' })) { break }
  Keys '{ENTER}'; Start-Sleep 3
}
Keys '{ESC}'

Add-PrinterPort -Name $pdf
Add-Printer -Name 'To a file' -DriverName 'Microsoft Print To PDF' -PortName $pdf
(New-Object -ComObject WScript.Network).SetDefaultPrinter('To a file')
$note = "$Out\print.freeink"
$pages = 'ruled', 'dark', 'graph' | ForEach-Object {
  @{ template = $_; items = @(@{ id = $_; kind = 'text'; text = "Trang $_"; x = 90; y = 120; w = 500; size = 60; color = '#db464c' }) }
}
$json = @{ app = 'FreeInk'; version = 2; note = @{ title = 'Print test'; pages = $pages } } | ConvertTo-Json -Depth 9
[IO.File]::WriteAllText($note, $json)

[Desk]::StartAsNormalUser("`"$Program`" `"$note`"")
[void](Until 'the app opens' { Get-Process $name -ErrorAction SilentlyContinue | Where-Object MainWindowTitle })
Start-Sleep 6
[void](Until 'the app shows the dark page' {
  # The second of three pages, from any of them.
  Front; Keys '{PGUP}{PGUP}{PGDN}'; Start-Sleep 2
  $dot = (Screen).GetPixel(500, 500)
  $dot.R -lt 60 -and $dot.B -gt 50
})
Picture '1-app'

$window = Open-Print-Window 'the print window opens'
Start-Sleep 3; $window.GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern).Close()
[void](Until 'the print window closes' { -not (Print-Window) })
$window = Open-Print-Window 'the print window opens again'
Start-Sleep 5; Front; Picture '2-print-window'

# The preview starts at the page on the screen, which is the dark one.
$place = $window.Current.BoundingRectangle
$screen = Screen; $dark = 0
foreach ($x in 1..29) { foreach ($y in 1..29) {
  $dot = $screen.GetPixel([Math]::Min($place.X + $place.Width * $x / 30, $screen.Width - 1), [Math]::Min($place.Y + $place.Height * $y / 30, $screen.Height - 1))
  if ($dot.R -lt 60 -and $dot.G -lt 80 -and $dot.B -lt 90) { $dark++ }
} }
if ($dark -lt 150) { throw "The window shows no preview: $dark of 841 dots are dark" }

$id = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::AutomationIdProperty, 'PrintButton')
$window.FindFirst('Descendants', $id).GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
[void](Until 'the pages are printed' { (Get-Item $pdf -ErrorAction SilentlyContinue).Length -and -not (Get-PrintJob 'To a file') })
Picture '3-printed'
Copy-Item $pdf $Out
$count = [regex]::Matches([IO.File]::ReadAllText($pdf, [Text.Encoding]::GetEncoding(28591)), '/MediaBox').Count
if ($count -ne 3) { throw "$count pages were printed instead of 3" }
Write-Host 'The print window shows a preview and prints all pages.'
