# Runs the Windows App Certification Kit, with which Microsoft checks packages for the Store:
#   powershell -File test-certification.ps1 <file.msix> <report.xml>
# It installs and starts the app: use a disposable computer, as an administrator.
param([string]$Package, [string]$Report)
$ErrorActionPreference = 'Stop'
$kit = "${env:ProgramFiles(x86)}\Windows Kits\10\App Certification Kit\appcert.exe"
$Package = (Resolve-Path $Package).Path
$Report = Join-Path (Get-Location) $Report
& $kit reset | Out-Null
& $kit test -appxpackagepath $Package -reportoutputpath $Report | Out-Host
if (-not (Test-Path $Report)) { throw 'The kit wrote no report' }
[xml]$result = Get-Content $Report
$tests = $result.SelectNodes('//TEST')
$tests | ForEach-Object {
  '{0,-8} {1}{2}' -f $_.RESULT.InnerText.Trim(), $_.NAME, $(if ($_.OPTIONAL -eq 'TRUE') { ' (optional)' })
}
$bad = @($tests | Where-Object { $_.RESULT.InnerText.Trim() -eq 'FAIL' })
$bad | ForEach-Object { "`n$($_.NAME):"; $_.MESSAGES.MESSAGE | ForEach-Object { "  $($_.TEXT)" } }
if ($bad | Where-Object { $_.OPTIONAL -ne 'TRUE' }) { exit 1 }
