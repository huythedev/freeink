# Print on a real Windows: open the print window of the app, cancel, open it again, look for the
# preview, press Enter and count the pages.
#   powershell -File freeink-rs/scripts/test-print.ps1 <FreeInk program> <folder for the pictures and the PDF>
# It presses keys, answers the first questions of Windows and adds a printer: use a disposable computer.
param([string]$Program, [string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
$Program = (Resolve-Path $Program).Path
$Out = (New-Item -ItemType Directory -Force $Out).FullName
$name = [IO.Path]::GetFileNameWithoutExtension($Program)
$pdf = 'C:\Users\Public\printed.pdf'

Add-Type -TypeDefinition @'
using System.Runtime.InteropServices;
public static class Desk {
  [DllImport("user32")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32")] static extern void mouse_event(int flags, int x, int y, int data, int extra);
  public static void Click(int x, int y) { SetCursorPos(x, y); mouse_event(2, 0, 0, 0, 0); mouse_event(4, 0, 0, 0, 0); }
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
function Front { [Desk]::Click(500, 10); Start-Sleep 1 }
# Windows can open a window of its own at any time, which gets the keys and covers the app: look at
# the screen after every key and press it again when nothing happened.
function Press($keys, $wait) { Front; Keys $keys; Start-Sleep $wait; Front }
# How many of 841 dots in the middle of the screen are as dark as the dark page.
function Dark {
  $screen = Screen; $dark = 0
  foreach ($x in 1..29) { foreach ($y in 1..29) {
    $dot = $screen.GetPixel($screen.Width * (0.2 + $x / 50), $screen.Height * (0.2 + $y / 50))
    if ($dot.R -lt 60 -and $dot.G -lt 80 -and $dot.B -lt 90) { $dark++ }
  } }
  $dark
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

Start-Process $Program "`"$note`""
[void](Until 'the app opens' { Get-Process $name -ErrorAction SilentlyContinue | Where-Object MainWindowTitle })
Start-Sleep 6
[void](Until 'the app shows the dark page' {
  # The second of three pages, from any of them.
  Press '{PGUP}{PGUP}{PGDN}' 2
  $dot = (Screen).GetPixel(500, 500)
  $dot.R -lt 60 -and $dot.B -gt 50
})
Picture '1-app'

# The window shows the dark page on a white paper, so less of the screen is dark.
$page = Dark
function Open { [void](Until 'the print window shows a preview' { Press '^p' 4; $dark = Dark; $dark -ge 60 -and $dark -le $page * 0.8 }) }
function Close($key) { [void](Until "$key closes the print window" { Press $key 1; (Dark) -ge $page * 0.9 }) }
Open; Picture '2-print-window'
Close '{ESC}'
Open
Close '{ENTER}'
[void](Until 'the pages are printed' { (Get-Item $pdf -ErrorAction SilentlyContinue).Length -and -not (Get-PrintJob 'To a file') })
Picture '3-printed'
Copy-Item $pdf $Out
$count = [regex]::Matches([IO.File]::ReadAllText($pdf, [Text.Encoding]::GetEncoding(28591)), '/MediaBox').Count
if ($count -ne 3) { throw "$count pages were printed instead of 3" }
Write-Host 'The print window shows a preview and prints all pages.'
