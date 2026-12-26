# Installs the Windows installer (or unpacks the portable zip), reads the interface, quits the program and removes it.
# It refuses to run where AllPeripheral is already installed or has settings.
# powershell -File packaging\smoke.ps1 dist\AllPeripheral-0.1.0-alpha.5-setup.exe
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

$installer = $File -like '*.exe'
if ($installer) {
    Invoke-Program (Resolve-Path $File).Path '/S' # It leaves the program running.
} else {
    $folder = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
    Expand-Archive $File $folder
    $folder = (Get-ChildItem $folder -Directory).FullName
    Start-Process "$folder\allperipheral.exe" '--background'
}
Wait-For 'the program to start' { Test-Path "$settings\address" }
$url, $key = (Get-Content "$settings\address" -Raw).Trim() -split '#'
if ((Invoke-WebRequest $url -UseBasicParsing).Content -notmatch '<title>AllPeripheral') { throw 'the page is not there' }
$state = Invoke-WebRequest "${url}api/state" -UseBasicParsing -Headers @{ Authorization = "Bearer $key" }
if ($state.Content -notmatch '"devices":') { throw 'the state is not there' }
Invoke-Program "$folder\allperipheral.exe" '--quit'
Wait-For 'the program to close' { -not (Get-Process allperipheral -ErrorAction SilentlyContinue) }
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
}
"ok $(Split-Path $File -Leaf)"
