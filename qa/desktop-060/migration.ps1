# Run only in a fresh, disposable hosted Windows VM.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'Hosted CI only' }
$repo = "https://github.com/cuminhbecube/VuNMix/releases/download"
$old = Join-Path $env:RUNNER_TEMP 'old-desktop'
$dir = Join-Path $env:LOCALAPPDATA 'Programs\VuNMix-Rust'
$data = Join-Path $env:LOCALAPPDATA 'VuNMix'
if ((Test-Path $old) -or (Test-Path $dir) -or (Test-Path $data) -or (Get-Process -Name VuNMix -ErrorAction SilentlyContinue)) { throw 'Clean runner required' }
function Fetch-SetupFile ($tag, $version, $digest) {
    $file = "VuNMix-Windows-Setup-$version.exe"
    curl.exe --retry 3 --max-time 120 -fsSL "$repo/$tag/$file" -o $file
    if ($LASTEXITCODE -ne 0 -or (Get-FileHash $file).Hash -ne $digest) {throw "Bad file $file"}
    return (Resolve-Path $file).Path
}
function Invoke-TestSetup ($setupFile, $arguments) {
    $app = Start-Process -FilePath $setupFile -ArgumentList $arguments -PassThru
    if (!$app.WaitForExit(90000)) { $app.Kill(); throw "Setup timeout" }
    return $app.ExitCode
}
$legacy = Fetch-SetupFile 'v0.5.3' '0.5.3' '520b19e2c1d1960cbacfee1704f9301cbc2f9bcfe1800d93a1c856d314502423'
$rust = Fetch-SetupFile 'desktop-v0.6.0' '0.6.0' '4efaa1caa5c1c71cb414b2f04a3d8a73055dcbdb8a1190caea26c224aa39e717'
$flags = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
$updater = "$flags /CLOSEAPPLICATIONS /FORCECLOSEAPPLICATIONS /RESTARTAPPLICATIONS"
$rc = Invoke-TestSetup $legacy ($flags + ' /DIR="' + $old + '" /LOG=old.log')
if ($rc -or !(Test-Path "$old\VuNMix.exe")) {throw "Legacy install failed $rc"}
Start-Sleep -Seconds 7
$legacyApps = @(Get-Process -Name VuNMix -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq "$old\VuNMix.exe"})
Write-Host "Legacy processes from 0.5.3 installer $($legacyApps.Count)"
foreach ($legacyApp in $legacyApps) { $legacyApp.Kill(); $legacyApp.WaitForExit(10000) | Out-Null }
# Simulate the same singleton held during handoff, without an actual firmware operation.
$lock = [System.Threading.Mutex]::new($false, 'Local\VuNMixDesktopSingleton')
try {
    $held = Invoke-TestSetup $rust "$updater /LOG=held.log"
    Write-Host "SETUP singleton held exit=$held installed=$(Test-Path "$dir\VuNMix.exe")"
} finally { $lock.Dispose() }
$installed = Invoke-TestSetup $rust "$updater /LOG=free.log"
if ($installed -or !(Test-Path "$dir\VuNMix.exe")) {throw "Rust install failed $installed"}
Start-Sleep -Seconds 2
$count = @(Get-Process -Name VuNMix -ErrorAction SilentlyContinue).Count
Write-Host "SETUP singleton free exit=$installed autolaunch=$count oldExists=$(Test-Path "$old\VuNMix.exe") newExists=$(Test-Path "$dir\VuNMix.exe")"
if ($count -ne 0) {throw 'Review startup behavior before running smoke test'}
New-Item $data -ItemType Directory -Force | Out-Null
$source = "$data\config.json"
'{"com_port":"COM22","run_on_startup":true,"auto_update_enabled":true,"auto_firmware_update_enabled":true,"settings":{"clock_style":15},"device_theme_id":14,"desktop_palette":"Light"}' | Set-Content $source -Encoding ascii
$before = (Get-FileHash $source).Hash
$rc = Invoke-TestSetup "$dir\VuNMix.exe" '--smoke-test'
if ($rc -or $before -ne (Get-FileHash $source).Hash) { throw "Migration or legacy preservation failed" }
$config = Get-Content "$data\rust-preview\config.json" -Raw | ConvertFrom-Json
Write-Host "MIGRATED port=$($config.com_port) clock=$($config.settings.clock_style) theme=$($config.device_theme_id) palette=$($config.desktop_palette) autoPC=$($config.auto_update_enabled) autoFW=$($config.auto_firmware_update_enabled) startup=$($config.run_on_startup)"
if ($config.com_port -ne 'COM22' -or $config.settings.clock_style -ne 15 -or $config.device_theme_id -ne 14) {throw 'Lost preferences'}
$rc = Invoke-TestSetup "$dir\unins000.exe" $flags
if ($rc -or !(Test-Path "$old\VuNMix.exe")) {throw 'Legacy rollback failed'}
Write-Host 'ROLLBACK old application and settings still present'
