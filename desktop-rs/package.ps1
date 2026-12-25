$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
$version = '0.6.2'
$portable = "VuNMix-Windows-Portable-$version.zip"
$installer = "VuNMix-Windows-Setup-$version.exe"
foreach ($folder in 'bundle','dist','screens','flasher') {
    if (Test-Path $folder) { Remove-Item -LiteralPath $folder -Recurse -Force }
    New-Item -ItemType Directory -Path $folder | Out-Null
}
Copy-Item target/release/vunmix-desktop.exe bundle/VuNMix.exe
Copy-Item ../desktop/assets/licenses bundle/ -Recurse
$source = 'https://github.com/esp-rs/espflash/releases/download/v4.7.0/espflash-x86_64-pc-windows-msvc.zip'
curl.exe -fLsS --retry 3 $source -o flasher/espflash.zip
if ($LASTEXITCODE -or (Get-FileHash flasher/espflash.zip).Hash -ne '2b10333e4f4f1a26024259b0cc1942ba17f27b3c530621c6111f4c10ac70213e') {throw "espflash archive checksum mismatch"}
Expand-Archive flasher/espflash.zip -DestinationPath flasher
$binary = Get-ChildItem flasher -Filter espflash.exe -Recurse
if ($binary.Count -ne 1) { throw "Missing flash utility" }
Copy-Item $binary.FullName bundle/
& .\bundle\espflash.exe write-bin --help
if ($LASTEXITCODE) { throw "espflash command check failed" }
Copy-Item README.md bundle/
if (Test-Path NOTICE.txt) { Copy-Item NOTICE.txt bundle/licenses/ }
$exe = (Resolve-Path bundle/VuNMix.exe).Path
if ((Get-Item $exe).VersionInfo.ProductVersion -notlike '0.6.2*') {throw 'Unexpected executable version'}
function Test-VuNMixWindow([string]$binaryPath) {
    Remove-Item screens/*.png -ErrorAction SilentlyContinue
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $proc = Start-Process $binaryPath -ArgumentList '--smoke-test' -PassThru -WorkingDirectory $PSScriptRoot
    if ($env:GITHUB_ACTIONS -eq 'true') {
        Start-Sleep -Milliseconds 600
        if (!$proc.HasExited) {
            $metrics = "smoke-$($proc.Id).csv"
            ./measure.ps1 -Minutes 0 -Output $metrics
            Get-Content $metrics
        }
    }
    if (!$proc.WaitForExit(100000)) {
        $proc.Kill()
        throw "UI smoke test timeout"
    }
    Write-Host "UI smoke test $binaryPath elapsed $($timer.ElapsedMilliseconds) ms for six pages"
    if ($proc.ExitCode -ne 0) { throw "UI smoke test failed with code $($proc.ExitCode)" }
    if ((Get-ChildItem screens/*.png).Count -ne 8) { throw 'Expected six pages and two additional palettes' }
}
Test-VuNMixWindow $exe
Compress-Archive -Path bundle/* -DestinationPath "dist/$portable" -CompressionLevel Optimal
$iscc = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Inno Setup 6\ISCC.exe'
if (!(Test-Path $iscc)) { choco install innosetup --no-progress -y }
& $iscc /Qp installer.iss
if ($LASTEXITCODE) {throw "Inno Setup failed"}
$setup = Start-Process "dist/$installer" -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LAUNCH=0 /LOG=install.log' -Wait -PassThru
if ($setup.ExitCode) {throw "Installer returned $($setup.ExitCode)"}
$dir = "$env:LOCALAPPDATA\Programs\VuNMix-Rust"
if ((Get-FileHash "$dir\VuNMix.exe").Hash -ne (Get-FileHash $exe).Hash) {throw "Installed executable mismatch"}
if ($env:GITHUB_ACTIONS -eq 'true') { $env:VUNMIX_CI_SERVICES = '1' }
Test-VuNMixWindow "$dir\VuNMix.exe"
Remove-Item Env:VUNMIX_CI_SERVICES -ErrorAction SilentlyContinue
$uninstaller = Start-Process "$dir\unins000.exe" -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -Wait -PassThru
if ($uninstaller.ExitCode) {throw "Uninstall failed"}
Push-Location dist
@($installer,$portable) | ForEach-Object { "$((Get-FileHash $_).Hash.ToLowerInvariant())  $_" } | Set-Content -Encoding ascii SHA256SUMS.txt
Get-Content SHA256SUMS.txt
Pop-Location
