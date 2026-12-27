# Run from PowerShell 7 after cargo build --locked --release -p smooth-shell.
#Requires -Version 7.0
param([string]$Destination = (Join-Path $PSScriptRoot '..\out'))
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$binary = Get-Item -LiteralPath (Join-Path $root 'target\release\smooth.exe')
$version = (Select-String -LiteralPath (Join-Path $root 'Cargo.toml') -Pattern '^version = "([\d.]+)"$' | Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $version) { throw 'Cannot read the workspace version' }
$name = "Smooth-U-Arke-$version"
$Destination = (New-Item -ItemType Directory -Path $Destination -Force).FullName
$folder = Join-Path $Destination $name
$archive = Join-Path $Destination "$name-Windows-x64.zip"
if ((Test-Path -LiteralPath $folder) -or (Test-Path -LiteralPath $archive)) {
    throw 'Select a fresh -Destination to preserve the existing package.'
}
$null = New-Item -ItemType Directory -Path $folder
$exe = Join-Path $folder 'Smooth U Arke.exe'
Copy-Item -LiteralPath $binary.FullName -Destination $exe
Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination $folder
Copy-Item -LiteralPath (Join-Path $root 'docs\Arke.md') -Destination (Join-Path $folder '使用说明.md')
$try = @('@echo off', 'start "" "%~dp0Smooth U Arke.exe" --try', '')
$quit = @('@echo off', 'start "" /wait "%~dp0Smooth U Arke.exe" --quit', 'start "" /wait "%~dp0Smooth U Arke.exe" --restore', '')
[IO.File]::WriteAllText((Join-Path $folder '先试用.cmd'), ($try -join "`r`n"), [Text.Encoding]::ASCII)
[IO.File]::WriteAllText((Join-Path $folder '退出并恢复任务栏.cmd'), ($quit -join "`r`n"), [Text.Encoding]::ASCII)
[IO.Compression.ZipFile]::CreateFromDirectory($folder, $archive, [IO.Compression.CompressionLevel]::Optimal, $true, [Text.Encoding]::UTF8)
Get-FileHash -LiteralPath $exe,$archive -Algorithm SHA256
