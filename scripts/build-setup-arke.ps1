#Requires -Version 7.0
# Build the release first with cargo build --locked --release -p smooth-shell.
param([string]$Destination = (Join-Path $PSScriptRoot '..\out'))
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$source = Join-Path $PSScriptRoot 'setup-arke'
$resources = Join-Path $root 'crates\shell\res'
$framework = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
$exe = Get-Item -LiteralPath (Join-Path $root 'target\release\smooth.exe')
$version = $exe.VersionInfo.ProductVersion
if ($exe.VersionInfo.ProductName -ne 'Smooth U Arke' -or $version -notmatch '^\d+\.\d+\.\d+$') {
    throw 'Expected a versioned Smooth U Arke executable.'
}
$destination = (New-Item -ItemType Directory -Force -Path $Destination).FullName
$name = "Smooth-U-Arke-$version-Setup-x64.exe"
$target = Join-Path $destination $name
if (Test-Path -LiteralPath $target) { throw 'Use a new -Destination to preserve the previous installer.' }
$work = (New-Item -ItemType Directory -Path (Join-Path $root ('target\setup-' + [guid]::NewGuid().ToString('N')))).FullName
$digest = (Get-FileHash -LiteralPath $exe.FullName -Algorithm SHA256).Hash
$metadata = 'static class Release { public const string Version = "' + $version + '"; public const string Digest = "' + $digest + '"; }'
Set-Content -LiteralPath "$work\Release.cs" -Value $metadata -Encoding ascii
$inputFile = $exe.OpenRead()
try {
    $packed = [IO.File]::Create("$work\app.gz")
    try {
        $zip = [IO.Compression.GZipStream]::new($packed, [IO.Compression.CompressionLevel]::Optimal)
        try { $inputFile.CopyTo($zip) } finally { $zip.Dispose() }
    } finally { $packed.Dispose() }
} finally { $inputFile.Dispose() }
if ((Get-FileHash -LiteralPath $exe.FullName -Algorithm SHA256).Hash -ne $digest) { throw 'Release changed during packaging.' }
$options = @(
    '/nologo', '/target:winexe', '/platform:x64', '/optimize+', '/warnaserror+', '/codepage:65001',
    "/out:$work\$name", "/win32icon:$resources\smooth.ico", "/win32manifest:$resources\smooth.manifest",
    "/reference:$framework\WPF\PresentationCore.dll", "/reference:$framework\WPF\PresentationFramework.dll",
    "/reference:$framework\WPF\WindowsBase.dll", "/reference:$framework\System.Xaml.dll",
    "/resource:$work\app.gz,app.gz", "/resource:$resources\smooth.ico,app.ico",
    "/resource:$source\Setup.xaml,Setup.xaml", "$source\Setup.cs", "$work\Release.cs"
)
& "$framework\csc.exe" @options
if ($LASTEXITCODE) { throw 'Installer compilation failed.' }
[IO.File]::Copy("$work\$name", $target, $false)
Get-FileHash -LiteralPath $target -Algorithm SHA256
