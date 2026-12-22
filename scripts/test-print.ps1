# Print from the real print window of Windows and keep pictures of it.
#   powershell -File scripts/test-print.ps1 <FreeInk program> <folder for the pictures and the PDF>
# It presses keys and changes the default printer: use a disposable computer.
param([string]$Program, [string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
$Program = (Resolve-Path $Program).Path
$Out = (New-Item -ItemType Directory -Force $Out).FullName

function Picture($name) {
  $s = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $b = New-Object System.Drawing.Bitmap $s.Width, $s.Height
  [System.Drawing.Graphics]::FromImage($b).CopyFromScreen($s.Location, [System.Drawing.Point]::Empty, $s.Size)
  $b.Save("$Out\$name.png")
}
function Until($what, $check, $seconds = 60) {
  for ($end = (Get-Date).AddSeconds($seconds); (Get-Date) -lt $end; Start-Sleep -Milliseconds 500) {
    $value = & $check
    if ($value) { return $value }
  }
  Picture 'timeout'
  Show-Windows
  throw "Timed out: $what"
}
$all = [System.Windows.Automation.Condition]::TrueCondition
$root = [System.Windows.Automation.AutomationElement]::RootElement
function Show-Windows {
  foreach ($w in $root.FindAll('Children', $all)) {
    $c = $w.Current
    Write-Host "WINDOW '$($c.Name)' $($c.ClassName) process $((Get-Process -Id $c.ProcessId).Name) $($c.BoundingRectangle)"
    if ($c.ClassName -in 'Shell_TrayWnd', 'Progman') { continue }
    foreach ($e in $w.FindAll('Descendants', $all)) {
      $c = $e.Current
      Write-Host "  $($c.ControlType.ProgrammaticName) '$($c.Name)' id '$($c.AutomationId)' enabled $($c.IsEnabled)"
    }
  }
}

(New-Object -ComObject WScript.Network).SetDefaultPrinter('Microsoft Print to PDF')
$note = "$Out\print.freeink"
$pages = 'ruled', 'dark', 'graph' | ForEach-Object {
  @{ template = $_; items = @(@{ id = $_; kind = 'text'; text = "Trang $_"; x = 90; y = 120; w = 500; size = 60; color = '#db464c' }) }
}
$json = @{ app = 'FreeInk'; version = 2; note = @{ title = 'Print test'; pages = $pages } } | ConvertTo-Json -Depth 9
[IO.File]::WriteAllText($note, $json)

# The print window turns away a program that runs as administrator, as everything here does.
runas /trustlevel:0x20000 "\`"$Program\`" \`"$note\`""
$name = [IO.Path]::GetFileNameWithoutExtension($Program)
$app = Until 'the app opens' { Get-Process $name -ErrorAction SilentlyContinue | Where-Object MainWindowTitle }
Start-Sleep 8
$shell = New-Object -ComObject WScript.Shell
[void]$shell.AppActivate($app.Id)
Start-Sleep 1
Picture '1-app'
[System.Windows.Forms.SendKeys]::SendWait('^p')
Start-Sleep 15
Picture '2-print-window'
Show-Windows
