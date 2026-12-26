# Puts a released FreeInk program into the package for the Microsoft Store:
#   powershell -File msix.ps1 -Program <FreeInk.exe> -Version 1.16.0 -Out <file.msix>
#     -Name <Identity/Name> -Publisher <Identity/Publisher> -PublisherName <name in the Store>
# The three names come from Partner Center (Product identity). The Store signs the package. With
# -TestCertificate it is signed for this computer, which then trusts it: use a disposable one.
param(
  [Parameter(Mandatory)][string]$Program,
  [Parameter(Mandatory)][string]$Version,
  [Parameter(Mandatory)][string]$Out,
  [string]$Name = 'FreeInk.Test',
  [string]$Publisher = 'CN=FreeInk Test',
  [string]$PublisherName = 'FreeInk Test',
  [switch]$TestCertificate
)
$ErrorActionPreference = 'Stop'
if ($Version -notmatch '^[1-9]\d*\.\d+\.\d+$') { throw "Not a version for the Store: $Version" }
Add-Type -AssemblyName System.Drawing
$kit = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" |
  Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $kit) { throw 'The Windows SDK is missing' }
function Kit($tool) {
  & (Join-Path $kit.DirectoryName $tool) $args | Out-Host
  if ($LASTEXITCODE) { throw "$tool failed ($LASTEXITCODE)" }
}

$work = Join-Path ([IO.Path]::GetTempPath()) "freeink-msix-$([guid]::NewGuid())"
$files = Join-Path $work 'files'
New-Item -ItemType Directory "$files\Assets" | Out-Null
Copy-Item $Program "$files\FreeInk.exe"

$logo = [Drawing.Image]::FromFile((Resolve-Path "$PSScriptRoot\..\..\assets\app.png"))
function Picture($file, $size, $share = 1) {
  $picture = New-Object Drawing.Bitmap $size, $size
  $canvas = [Drawing.Graphics]::FromImage($picture)
  $canvas.InterpolationMode = 'HighQualityBicubic'
  $canvas.PixelOffsetMode = 'HighQuality'
  $side = $size * $share
  $canvas.DrawImage($logo, [Drawing.RectangleF]::new(($size - $side) / 2, ($size - $side) / 2, $side, $side))
  $picture.Save("$files\Assets\$file.png")
  $canvas.Dispose(); $picture.Dispose()
}
foreach ($scale in 100, 200, 400) {
  Picture "StoreLogo.scale-$scale" (50 * $scale / 100)
  Picture "Icon.scale-$scale" (44 * $scale / 100)
  Picture "Tile.scale-$scale" (150 * $scale / 100) 0.6
}
# The taskbar, Start and Explorer. "Unplated" has no square of the accent color behind it.
foreach ($size in 16, 24, 32, 48, 256) {
  foreach ($look in '', '_altform-unplated', '_altform-lightunplated') { Picture "Icon.targetsize-$size$look" $size }
}
$logo.Dispose()

$manifest = [IO.File]::ReadAllText("$PSScriptRoot\AppxManifest.xml")
$values = @{ Name = $Name; Publisher = $Publisher; PublisherName = $PublisherName; Version = $Version }
foreach ($key in $values.Keys) {
  $manifest = $manifest.Replace("{$key}", [Security.SecurityElement]::Escape($values[$key]))
}
[IO.File]::WriteAllText("$files\AppxManifest.xml", $manifest)

# The list of the pictures by size. One package holds them all, so nothing may be split off.
$list = "$work\pri.xml"
Kit makepri.exe createconfig /cf $list /dq en-US /o
[xml]$config = Get-Content $list
$config.SelectNodes('//packaging') | ForEach-Object { [void]$_.ParentNode.RemoveChild($_) }
$config.Save($list)
Kit makepri.exe new /pr $files /cf $list /mn "$files\AppxManifest.xml" /of "$files\resources.pri" /o

# This also checks the manifest.
Kit makeappx.exe pack /o /h SHA256 /d $files /p $Out
if ($TestCertificate) {
  $mine = Get-ChildItem Cert:\CurrentUser\My | Where-Object Subject -eq $Publisher | Select-Object -First 1
  if (-not $mine) {
    $mine = New-SelfSignedCertificate -Type Custom -Subject $Publisher -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My `
      -TextExtension '2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}'
    Export-Certificate -Cert $mine -FilePath "$work\test.cer" | Out-Null
    Import-Certificate "$work\test.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
  }
  Kit signtool.exe sign /q /fd SHA256 /sha1 $mine.Thumbprint $Out
}
Remove-Item -Recurse -Force $work
