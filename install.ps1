& {
    $ErrorActionPreference = 'Stop'
    if (-not [Environment]::Is64BitOperatingSystem) { throw 'Bough requires 64-bit Windows.' }
    $version = '0.1.1'
    $hash = '2c5ea077d83e6a4329aa286950a03f734fb1790f0e0d3b00f5b2557c38b2ab59'
    $url = "https://github.com/Vs153698/bough/releases/download/v$version/bough-$version-windows-x86_64.zip"
    $dest = if ($env:BOUGH_BIN_DIR) { $env:BOUGH_BIN_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\Bough' }
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
    New-Item -Type Directory -Path $tmp | Out-Null
    try {
        $zip = Join-Path $tmp 'bough.zip'
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip
        if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $hash) { throw 'Bough checksum mismatch' }
        Expand-Archive -LiteralPath $zip -DestinationPath $tmp
        $exe = Join-Path $tmp 'bough.exe'
        if ((& $exe --version) -ne "bough $version") { throw 'Unexpected executable version' }
        New-Item -Type Directory -Force -Path $dest | Out-Null
        Copy-Item -LiteralPath $exe -Destination (Join-Path $dest 'bough.exe') -Force
        if (-not $env:BOUGH_BIN_DIR) {
            $old = [Environment]::GetEnvironmentVariable('Path','User')
            if (($old -split ';') -notcontains $dest) {
                [Environment]::SetEnvironmentVariable('Path',("$old;$dest").TrimStart(';'),'User')
            }
        }
        $env:Path = "$dest;$env:Path"
        Write-Host "Installed Bough $version. Run bough ui"
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force
    }
}
