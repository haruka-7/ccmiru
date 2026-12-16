# Installe la derniere version de ccmiru (Windows).
#   powershell -ExecutionPolicy Bypass -c "irm https://github.com/haruka-7/ccmiru/releases/latest/download/ccmiru-installer.ps1 | iex"
#
# Dossier d'installation : $env:CCMIRU_INSTALL_DIR, sinon %USERPROFILE%\.local\bin.
# Le PATH n'est pas modifie. Le script est execute via "iex" dans la session de
# l'utilisateur : tout est dans un bloc local et il n'y a jamais de "exit".

& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $baseUrl = if ($env:CCMIRU_DOWNLOAD_URL) { $env:CCMIRU_DOWNLOAD_URL } else { 'https://github.com/haruka-7/ccmiru/releases/latest/download' }
    $archive = 'ccmiru-x86_64-pc-windows-msvc.zip'
    $dir = if ($env:CCMIRU_INSTALL_DIR) { $env:CCMIRU_INSTALL_DIR } else { Join-Path $env:USERPROFILE '.local\bin' }
    $exe = Join-Path $dir 'ccmiru.exe'
    $old = "$exe.old"

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ('ccmiru-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        # Dossier local (tests) ou URL.
        function Get-Asset([string]$name) {
            $dest = Join-Path $tmp $name
            try {
                if (Test-Path -LiteralPath $baseUrl -PathType Container) {
                    Copy-Item -LiteralPath (Join-Path $baseUrl $name) -Destination $dest
                }
                else {
                    Invoke-WebRequest -UseBasicParsing -Uri "$baseUrl/$name" -OutFile $dest
                }
            }
            catch {
                throw "ccmiru-installer: cannot download $baseUrl/$name"
            }
        }

        Write-Host "Downloading $archive"
        Get-Asset $archive
        Get-Asset "$archive.sha256"

        Write-Host 'Verifying checksum'
        $zip = Join-Path $tmp $archive
        $expected = ((Get-Content -LiteralPath "$zip.sha256" -Raw).Trim() -split '\s+')[0]
        if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $expected) {
            throw "ccmiru-installer: checksum mismatch for $archive"
        }

        Expand-Archive -LiteralPath $zip -DestinationPath (Join-Path $tmp 'x')

        New-Item -ItemType Directory -Path $dir -Force | Out-Null

        # Un exe en cours d'execution ne s'ecrase pas mais se renomme : on le met de cote.
        if (Test-Path -LiteralPath $old) {
            try { Remove-Item -LiteralPath $old -Force }
            catch { throw "ccmiru-installer: cannot remove $old. Close every running ccmiru and retry." }
        }
        $hadOld = Test-Path -LiteralPath $exe
        if ($hadOld) { Move-Item -LiteralPath $exe -Destination $old }
        try {
            Copy-Item -LiteralPath (Join-Path $tmp 'x\ccmiru.exe') -Destination $exe
        }
        catch {
            if ($hadOld) { Move-Item -LiteralPath $old -Destination $exe -Force }
            throw "ccmiru-installer: cannot install $exe"
        }

        $version = & $exe --version
        if ($LASTEXITCODE -eq 0) { Write-Host "Installed $version in $exe" } else { Write-Host "Installed ccmiru in $exe" }

        $onPath = $env:Path -split ';' | Where-Object { $_.TrimEnd('\') -eq $dir.TrimEnd('\') }
        if (-not $onPath) {
            Write-Host ''
            Write-Host "$dir is not in your PATH. To add it for your user, run:"
            Write-Host "    [Environment]::SetEnvironmentVariable('Path', '$dir;' + [Environment]::GetEnvironmentVariable('Path', 'User'), 'User')"
        }
    }
    finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
}
