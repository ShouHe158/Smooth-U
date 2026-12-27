#Requires -Version 5.1
# Use Windows PowerShell (Desktop, STA) so this runs in the same CLR as Setup.
# No installation or changes to the user's running taskbar.
param([Parameter(Mandatory)][string]$Installer)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$temp = (New-Item -ItemType Directory -Path (Join-Path $root ('target\check-setup-' + [guid]::NewGuid().ToString('N')))).FullName
$env:TEMP = $env:TMP = $temp
Add-Type -AssemblyName PresentationFramework,PresentationCore,WindowsBase
$assembly = [Reflection.Assembly]::LoadFile((Get-Item -LiteralPath $Installer).FullName)
$setup = $assembly.GetType('Setup', $true)
$window = $setup::CreateWindow()
$canvas = $window.Content
$canvas.Measure([Windows.Size]::new(510, 1000))
$canvas.Arrange([Windows.Rect]::new(0,0,510,$canvas.DesiredSize.Height))
$canvas.UpdateLayout()
if ($canvas.ActualWidth -lt 300 -or $canvas.ActualHeight -lt 200) { throw 'No installer layout' }
if (-not $window.FindName('Logo').Source -or -not $window.FindName('Install').IsEnabled) { throw 'Missing icon or install action' }
$bitmap = [Windows.Media.Imaging.RenderTargetBitmap]::new([int]($canvas.ActualWidth * 1.5), [int]($canvas.ActualHeight * 1.5), 144, 144, [Windows.Media.PixelFormats]::Pbgra32)
$bitmap.Render($canvas)
$png = [Windows.Media.Imaging.PngBitmapEncoder]::new()
$png.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
$file = [IO.File]::Create("$temp\window.png")
try { $png.Save($file) } finally { $file.Dispose() }
Write-Output "$temp\window.png"
$window.Close()
$expected = (Get-FileHash -LiteralPath "$root\target\release\smooth.exe").Hash
$script:staged = $null
$script:steps = @()
$inspect = [Func[Diagnostics.ProcessStartInfo,int]]{
    param($request)
    if ($request.UseShellExecute) { throw 'Invalid install request' }
    $script:steps += $request.Arguments
    if ($request.Arguments -eq '--quit') { return 0 }
    if ($request.Arguments -ne '--install') { throw 'Unexpected command' }
    $script:staged = $request.FileName
    if ((Get-FileHash -LiteralPath $script:staged).Hash -ne $expected) { throw 'Payload mismatch' }
    # Exercise reading and running from staging. Never submit the install command here.
    [IO.File]::Copy($script:staged, "$temp\copied.exe")
    $request.Arguments = '--help'
    $request.CreateNoWindow = $true
    $child = [Diagnostics.Process]::Start($request)
    try {
        if (-not $child.WaitForExit(10000)) { throw 'Test program did not exit' }
        return $child.ExitCode
    } finally { $child.Dispose() }
}
if ($setup::WithPayload($inspect) -ne 0 -or -not $script:staged -or (Test-Path -LiteralPath $script:staged)) { throw 'Staging test failed' }
if (($script:steps -join ' ') -ne '--quit --install') { throw 'Wrong command sequence' }
if ((Get-FileHash -LiteralPath "$temp\copied.exe").Hash -ne $expected) { throw 'Copy mismatch' }
Write-Output "Verified embedded executable, native --install request, --help smoke test and staging cleanup. SHA256 $expected"
