# Only exercise packages on a fresh GitHub-hosted Windows runner.
$ErrorActionPreference='Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {throw 'Disposable hosted Windows CI required'}
Set-Location (Join-Path $PSScriptRoot '../..')
$dir="$env:LOCALAPPDATA\Programs\VuNMix-Rust"
$legacy="$env:RUNNER_TEMP\VuNMix-Legacy"
$runKey='HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if ((Test-Path $dir) -or (Test-Path $legacy) -or (Get-Process VuNMix -ErrorAction SilentlyContinue)) {throw 'Unexpected existing install'}
function Get-OriginalSetup($tag,$version,$hash) {
    $name="VuNMix-Windows-Setup-$version.exe"
    curl.exe -fsSL --retry 3 --max-time 120 "https://github.com/cuminhbecube/VuNMix/releases/download/$tag/$name" -o $name
    if ($LASTEXITCODE -or (Get-FileHash $name).Hash -ne $hash) {throw "Invalid $name"}
    return (Resolve-Path $name).Path
}
function Wait-Install($proc) {
    if (!$proc.WaitForExit(90000)) {throw 'Setup timeout'}
    return $proc.ExitCode
}
function Invoke-Install($file,$flags) {
    $proc=Start-Process $file -ArgumentList $flags -PassThru
    if ((Wait-Install $proc) -ne 0) {throw "Setup failed $file with exit $($proc.ExitCode)"}
}
function Remove-TestInstall {
    # Inno can allocate a different uninsNNN file after a rapid reinstall.
    $key='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{2A586892-E0AA-4288-BC1F-207A3BE9AF3B}_is1'
    $registered=(Get-ItemPropertyValue -LiteralPath $key -Name UninstallString).Trim('"')
    if ((Split-Path $registered -Parent) -ne $dir -or (Split-Path $registered -Leaf) -notmatch '^unins\d+\.exe$') {
        throw "Unexpected uninstall path $registered"
    }
    Write-Host "Registered uninstaller $registered"
    Invoke-Install $registered '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
    for ($i=0;$i -lt 30 -and ((Test-Path $registered) -or (Test-Path "$dir\VuNMix.exe"));$i++) {
        Start-Sleep -Milliseconds 500
    }
    if ((Test-Path $key) -or (Test-Path "$dir\VuNMix.exe") -or !(Test-Path "$legacy\VuNMix.exe")) { throw 'Rollback failed' }
    Write-Host 'PASS uninstall and rollback'
}
function Assert-Running($path) {
    for ($i=0;$i -lt 25;$i++){
        Start-Sleep -Seconds 1
        $apps=@(Get-Process VuNMix -ErrorAction SilentlyContinue)
        if ($apps.Count -eq 1 -and $apps[0].Path -eq $path){
            Start-Sleep -Seconds 2
            if (!$apps[0].HasExited -and @(Get-Process VuNMix).Count -eq 1){return $apps[0]}
        }
    }
    throw "Expected exactly one instance of $path"
}
function Stop-TestCopy($app) {
    if ($app.Path -notin @("$dir\VuNMix.exe","$legacy\VuNMix.exe")) {throw 'Unexpected executable'}
    $app.Kill()
    if (!$app.WaitForExit(15000)) {throw 'Process is still running'}
}
$old=Get-OriginalSetup v0.5.3 0.5.3 520b19e2c1d1960cbacfee1704f9301cbc2f9bcfe1800d93a1c856d314502423
$preview=Get-OriginalSetup desktop-v0.6.0 0.6.0 4efaa1caa5c1c71cb414b2f04a3d8a73055dcbdb8a1190caea26c224aa39e717
$stable=Get-OriginalSetup v0.6.1 0.6.1 4f79f9a8d28cc8b2e3a570e561450a5de8b1bd413f566c3f368df284f9b11a1d
$new=(Resolve-Path dist/VuNMix-Windows-Setup-0.6.2.exe).Path
$flags='/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
$handoff=(Get-Content legacy-flags.json -Raw | ConvertFrom-Json) -join ' '
$flash=[System.Threading.Mutex]::new($false,'Local\VuNMixFlash')
try {
    $denied=Start-Process $new -ArgumentList "$handoff /LOG=busy.log" -PassThru
    if ((Wait-Install $denied) -eq 0 -or (Test-Path "$dir\VuNMix.exe")) {throw 'Flash mutex was ignored'}
    Write-Host 'PASS active firmware lock blocks setup'
} finally {$flash.Dispose()}
Invoke-Install $old ($flags+' /DIR="'+$legacy+'"')
$python=Assert-Running "$legacy\VuNMix.exe"
if (!(Test-Path $runKey)) {New-Item $runKey -Force | Out-Null}
Set-ItemProperty -Path $runKey -Name VuNMix -Value ('"'+$legacy+'\VuNMix.exe"')
$setup=Start-Process $new -ArgumentList "$handoff /LOG=python.log" -PassThru
Start-Sleep -Seconds 3
if ($setup.HasExited) {throw 'Did not wait for client to exit'}
Stop-TestCopy $python
if ((Wait-Install $setup) -ne 0) {throw 'Legacy silent install failed'}
$r=Assert-Running "$dir\VuNMix.exe"
if ((Get-Item $r.Path).VersionInfo.ProductVersion -notlike '0.6.2*') {throw 'Wrong version after Python upgrade'}
if ((Get-ItemPropertyValue $runKey VuNMix) -notlike "*VuNMix-Rust\VuNMix.exe*") {throw 'Stale Run key'}
if (!(Test-Path "$legacy\VuNMix.exe")) {throw 'Lost Python fallback'}
Write-Host 'PASS Python 0.5.3 -> Rust 0.6.2, Run key, single launch, old executable retained'
Stop-TestCopy $r
Remove-TestInstall
foreach ($from in '0.6.0','0.6.1') {
    $source=if ($from -eq '0.6.0') { $preview } else { $stable }
    Invoke-Install $source ($flags+' /LAUNCH=0')
    $cfg="$env:LOCALAPPDATA\VuNMix\rust-preview\config.json"
    $data=Get-Content $cfg -Raw | ConvertFrom-Json
    $data.settings.clock_style=15
    $data.device_theme_id=14
    $data.auto_update_enabled=$true
    $data | ConvertTo-Json -Depth 8 | Set-Content -Encoding utf8NoBOM $cfg
    if ((Get-Item "$dir\VuNMix.exe").VersionInfo.ProductVersion -notlike "$from*") {throw "Invalid source $from"}
    $original=Start-Process "$dir\VuNMix.exe" -PassThru
    $null=Assert-Running "$dir\VuNMix.exe"
    $setup=Start-Process $new -ArgumentList "$flags /LOG=from-$from.log" -PassThru
    Start-Sleep -Seconds 3
    if ($setup.HasExited) {throw 'Did not wait for Rust'}
    Stop-TestCopy $original
    if ((Wait-Install $setup) -ne 0) {throw 'Rust replacement failed'}
    $r=Assert-Running "$dir\VuNMix.exe"
    if ((Get-Item $r.Path).VersionInfo.ProductVersion -notlike '0.6.2*') {throw 'Wrong version'}
    $data=Get-Content $cfg -Raw | ConvertFrom-Json
    if ($data.settings.clock_style -ne 15 -or $data.device_theme_id -ne 14 -or !$data.auto_update_enabled) {throw 'Settings lost'}
    Write-Host "PASS Rust $from -> Rust 0.6.2, one process, settings preserved"
    Stop-TestCopy $r
    Remove-TestInstall
}
