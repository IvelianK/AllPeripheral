# Installs the Windows installer (or unpacks the portable zip), reads the interface, quits the program, updates it over the settings of an
# earlier version and removes it.
# It refuses to run where AllPeripheral is already installed or has settings.
# powershell -File packaging\smoke.ps1 dist\AllPeripheral-0.1.0-alpha.10-setup.exe
param([Parameter(Mandatory)][string]$File)
$ErrorActionPreference = 'Stop'
$settings = "$env:APPDATA\AllPeripheral"
$folder = "$env:LOCALAPPDATA\Programs\AllPeripheral"
if ((Test-Path $settings) -or (Test-Path $folder)) { throw 'AllPeripheral is already on this computer' }

function Wait-For([string]$What, [scriptblock]$Check) {
    foreach ($i in 1..60) {
        if (& $Check) { return }
        Start-Sleep -Milliseconds 500
    }
    throw "timed out: $What"
}
function Invoke-Program([string]$Path, [string]$Arguments) {
    $p = Start-Process $Path $Arguments -PassThru
    $null = $p.Handle # Without it, Windows PowerShell loses the exit code.
    if (-not $p.WaitForExit(60000)) { throw "$Path does not finish" }
    if ($p.ExitCode) { throw "$Path ended with $($p.ExitCode)" }
}
# Installs it over what there is, or starts the portable one, and waits for its page.
function Start-Program {
    Remove-Item "$settings\address" -ErrorAction SilentlyContinue
    if ($installer) {
        Invoke-Program (Resolve-Path $File).Path '/S' # It leaves the program running.
    } else {
        Start-Process "$folder\allperipheral.exe" '--background'
    }
    Wait-For 'the program to start' { Test-Path "$settings\address" }
}
function Stop-Program {
    Invoke-Program "$folder\allperipheral.exe" '--quit'
    Wait-For 'the program to close' { -not (Get-Process allperipheral -ErrorAction SilentlyContinue) }
}
function Get-Hash([string]$Path) { (Get-FileHash $Path -Algorithm SHA256).Hash }
function Get-Part([string]$Path) {
    $c = Get-Content $Path -Raw -Encoding UTF8 | ConvertFrom-Json
    ConvertTo-Json @($c.devices, $c.soft) -Depth 50 -Compress
}

$installer = $File -like '*.exe'
if (-not $installer) {
    $folder = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
    Expand-Archive $File $folder
    $folder = (Get-ChildItem $folder -Directory).FullName
}
Start-Program
$url, $key = (Get-Content "$settings\address" -Raw).Trim() -split '#'
if ((Invoke-WebRequest $url -UseBasicParsing).Content -notmatch '<title>AllPeripheral') { throw 'the page is not there' }
$state = Invoke-WebRequest "${url}api/state" -UseBasicParsing -Headers @{ Authorization = "Bearer $key" }
if ($state.Content -notmatch '"devices":') { throw 'the state is not there' }
Stop-Program

# An update keeps the settings, and a copy of how they were.
$config = "$settings\config.json"
$old = "$PSScriptRoot\..\src\store\saved\0.1.0-alpha.2.json"
Copy-Item $old $config
Start-Program
Stop-Program
if ((Get-Part $config) -cne (Get-Part $old)) { throw 'the update changed the settings' }
$copies = @(Get-ChildItem $settings -Filter 'config.backup-*.json')
if ($copies.Count -ne 1 -or (Get-Hash $copies[0].FullName) -ne (Get-Hash $old)) { throw 'the update kept no copy of the settings' }
# The same version again does not even touch the file.
$before = Get-Hash $config
Start-Program
Stop-Program
if ((Get-Hash $config) -ne $before) { throw 'installing it again changed the settings' }

if ($installer) {
    # Only on a test machine: what it wrote for Equalizer APO goes away with it.
    if ($env:CI) {
        $apo = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
        $null = New-Item $apo -ItemType Directory
        Set-Content "$apo\config.txt" "Include: AllPeripheral.txt`r`nPreamp: -6 dB" -Encoding ascii
        Set-Content "$apo\AllPeripheral.txt" '' -Encoding ascii
        $null = New-Item 'HKLM:\SOFTWARE\EqualizerAPO'
        Set-ItemProperty 'HKLM:\SOFTWARE\EqualizerAPO' ConfigPath $apo
        Set-ItemProperty 'HKLM:\SOFTWARE\EqualizerAPO' InstallPath $apo
    }
    Invoke-Program "$folder\uninstall.exe" '/S'
    Wait-For 'the program to be removed' { -not (Test-Path $folder) }
    if ($env:CI -and ((Test-Path "$apo\AllPeripheral.txt") -or (Get-Content "$apo\config.txt" -Raw).Trim() -ne 'Preamp: -6 dB')) { throw 'the equalizer is still in Equalizer APO' }
    # "Also delete my settings" has to be chosen.
    if ((Get-Hash $config) -ne $before) { throw 'the settings went away with the program' }
}
"ok $(Split-Path $File -Leaf)"
