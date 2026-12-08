# Tests de ccmiru-installer.ps1 : l'installeur est lancé sur une fausse release
# locale (CCMIRU_DOWNLOAD_URL = dossier local), dans un USERPROFILE temporaire.
#   powershell -NoProfile -ExecutionPolicy Bypass -File install\test-installer.ps1
$ErrorActionPreference = 'Stop'

$installer = Join-Path $PSScriptRoot 'ccmiru-installer.ps1'
$T = Join-Path ([IO.Path]::GetTempPath()) ("ccmiru-test-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $T | Out-Null

$archive = 'ccmiru-x86_64-pc-windows-msvc.zip'
$rel = Join-Path $T 'release'
$global:out = ''

# Fausse release : un vrai exécutable console qui sort en 0.
function New-Release {
    Remove-Item $rel -Recurse -Force -ErrorAction SilentlyContinue
    $pkg = Join-Path $rel 'pkg'
    New-Item -ItemType Directory -Path $pkg | Out-Null
    Copy-Item "$env:SystemRoot\System32\whoami.exe" (Join-Path $pkg 'ccmiru.exe')
    foreach ($f in 'README.md', 'LICENSE', 'CHANGELOG.md') { Set-Content (Join-Path $pkg $f) $f }
    Compress-Archive -Path (Join-Path $pkg '*') -DestinationPath (Join-Path $rel $archive)
    $hash = (Get-FileHash (Join-Path $rel $archive) -Algorithm SHA256).Hash.ToLower()
    [IO.File]::WriteAllText((Join-Path $rel "$archive.sha256"), "$hash  $archive`n")
}

# Lance l'installeur dans un processus séparé ; renvoie son code de sortie.
function Invoke-Installer([hashtable]$EnvVars) {
    $home_ = Join-Path $T 'home'
    New-Item -ItemType Directory -Path $home_ -Force | Out-Null
    $ErrorActionPreference = "Continue"   # la stderr de l enfant ne doit pas lever d erreur
    $saved = @{}
    $vars = @{ USERPROFILE = $home_; CCMIRU_DOWNLOAD_URL = $rel; CCMIRU_INSTALL_DIR = $null }
    foreach ($k in $EnvVars.Keys) { $vars[$k] = $EnvVars[$k] }
    foreach ($k in $vars.Keys) {
        $saved[$k] = [Environment]::GetEnvironmentVariable($k)
        [Environment]::SetEnvironmentVariable($k, $vars[$k])
    }
    try {
        $global:out = (& powershell -NoProfile -ExecutionPolicy Bypass -File $installer 2>&1 | Out-String)
        return $LASTEXITCODE
    }
    finally {
        foreach ($k in $saved.Keys) { [Environment]::SetEnvironmentVariable($k, $saved[$k]) }
    }
}

function Assert($cond, $name) {
    if (-not $cond) {
        Write-Host "FAIL $name"
        Write-Host $global:out
        exit 1
    }
}
function Pass($name) { Write-Host "ok $name" }
function Same-Bytes($a, $b) { (Get-FileHash $a).Hash -eq (Get-FileHash $b).Hash }

try {
    New-Release
    $src = Join-Path $rel 'pkg\ccmiru.exe'

    $n = 'installs_into_install_dir'
    $d = Join-Path $T 'bin'
    $code = Invoke-Installer @{ CCMIRU_INSTALL_DIR = $d }
    Assert ($code -eq 0 -and (Same-Bytes "$d\ccmiru.exe" $src)) $n
    Pass $n

    $n = 'installs_into_dir_with_spaces'
    $d = Join-Path $T 'with space\bin'
    $code = Invoke-Installer @{ CCMIRU_INSTALL_DIR = $d }
    Assert ($code -eq 0 -and (Test-Path "$d\ccmiru.exe")) $n
    Pass $n

    $n = 'defaults_to_userprofile'
    $code = Invoke-Installer @{}
    Assert ($code -eq 0 -and (Test-Path "$T\home\.local\bin\ccmiru.exe")) $n
    Pass $n

    $n = 'prints_path_hint'
    $code = Invoke-Installer @{ CCMIRU_INSTALL_DIR = (Join-Path $T 'hint') }
    Assert ($code -eq 0 -and $global:out -match 'PATH') $n
    Pass $n

    $n = 'rejects_bad_checksum'
    $d = Join-Path $T 'bad'
    [IO.File]::WriteAllText("$rel\$archive.sha256", ('0' * 64) + "  $archive`n")
    $code = Invoke-Installer @{ CCMIRU_INSTALL_DIR = $d }
    Assert ($code -eq 1 -and -not (Test-Path "$d\ccmiru.exe")) $n
    New-Release
    Pass $n

    $n = 'missing_asset_keeps_old_binary'
    $d = Join-Path $T 'keep'
    New-Item -ItemType Directory -Path $d | Out-Null
    Set-Content "$d\ccmiru.exe" 'old'
    Remove-Item "$rel\$archive"
    $code = Invoke-Installer @{ CCMIRU_INSTALL_DIR = $d }
    Assert ($code -eq 1 -and ((Get-Content "$d\ccmiru.exe" -Raw).Trim() -eq 'old') -and -not (Test-Path "$d\ccmiru.exe.old")) $n
    New-Release
    Pass $n

    $n = 'replaces_existing_binary'
    $d = Join-Path $T 'upd'
    New-Item -ItemType Directory -Path $d | Out-Null
    Set-Content "$d\ccmiru.exe" 'old'
    $code = Invoke-Installer @{ CCMIRU_INSTALL_DIR = $d }
    Assert ($code -eq 0 -and (Same-Bytes "$d\ccmiru.exe" $src) -and ((Get-Content "$d\ccmiru.exe.old" -Raw).Trim() -eq 'old')) $n
    Pass $n

    $n = 'replaces_running_binary'
    $d = Join-Path $T 'run'
    New-Item -ItemType Directory -Path $d | Out-Null
    Copy-Item "$env:SystemRoot\System32\whoami.exe" "$d\ccmiru.exe"
    $fs = [IO.File]::Open("$d\ccmiru.exe", 'Open', 'Read', 'Read, Delete')
    try { $code = Invoke-Installer @{ CCMIRU_INSTALL_DIR = $d } } finally { $fs.Close() }
    Assert ($code -eq 0 -and (Test-Path "$d\ccmiru.exe.old") -and (Test-Path "$d\ccmiru.exe")) $n
    Pass $n

    $n = 'removes_stale_old'
    $d = Join-Path $T 'stale'
    New-Item -ItemType Directory -Path $d | Out-Null
    Set-Content "$d\ccmiru.exe" 'current'
    Set-Content "$d\ccmiru.exe.old" 'stale'
    $code = Invoke-Installer @{ CCMIRU_INSTALL_DIR = $d }
    Assert ($code -eq 0 -and (Same-Bytes "$d\ccmiru.exe" $src) -and ((Get-Content "$d\ccmiru.exe.old" -Raw).Trim() -eq 'current')) $n
    Pass $n

    $n = 'locked_old_fails_cleanly'
    $d = Join-Path $T 'locked'
    New-Item -ItemType Directory -Path $d | Out-Null
    Set-Content "$d\ccmiru.exe" 'current'
    Set-Content "$d\ccmiru.exe.old" 'locked'
    $fs = [IO.File]::Open("$d\ccmiru.exe.old", 'Open', 'Read', 'None')
    try { $code = Invoke-Installer @{ CCMIRU_INSTALL_DIR = $d } } finally { $fs.Close() }
    Assert ($code -eq 1 -and $global:out -match 'close' -and ((Get-Content "$d\ccmiru.exe" -Raw).Trim() -eq 'current')) $n
    Pass $n

    Write-Host 'all installer tests passed'
}
finally {
    Remove-Item $T -Recurse -Force -ErrorAction SilentlyContinue
}
