# Runs install.ps1 against a made-up release in a temporary folder. It needs
# Windows PowerShell 5.1, which can build the small programs used here.
# The installer edits the user's PATH, so this runs only in CI, and restores it.
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'this test changes the user PATH for a moment, so it runs only in CI' }

$script = Join-Path $PSScriptRoot 'install.ps1'
$work = Join-Path ([IO.Path]::GetTempPath()) "murmur-test-$([IO.Path]::GetRandomFileName())"
$site = Join-Path $work 'site'
$bin = Join-Path $work 'my programs'
$name = 'murmur-x86_64-pc-windows-msvc'
$latest = Join-Path $site 'latest\download'
$failures = 0

function Publish($version) {
    $staging = Join-Path $work "staging-$version"
    $folder = Join-Path $site "download\v$version"
    New-Item -ItemType Directory -Force "$staging\$name", $folder, $latest | Out-Null
    $class = 'Fake' + ($version -replace '\.', '_')
    Add-Type -OutputType ConsoleApplication -OutputAssembly "$staging\$name\murmur.exe" -TypeDefinition @"
public class $class {
    public static void Main(string[] args) {
        System.Console.WriteLine("murmur $version");
        if (args.Length > 0 && args[0] == "wait") System.Threading.Thread.Sleep(60000);
    }
}
"@
    Compress-Archive -Force -Path "$staging\$name" -DestinationPath "$folder\$name.zip"
    $sum = (Get-FileHash "$folder\$name.zip" -Algorithm SHA256).Hash.ToLower()
    [IO.File]::WriteAllText("$folder\SHA256SUMS", "$sum  $name.zip`n")
    Copy-Item "$folder\*" $latest -Force
}

# Runs the installer as a file and returns its exit code. $output has the text.
function Install($settings = @{}) {
    $env:MURMUR_BASE_URL = 'file:///' + ($site -replace '\\', '/')
    $env:MURMUR_BIN = $bin
    $env:MURMUR_NO_SETUP = '1'
    $env:MURMUR_VERSION = ''
    foreach ($key in $settings.Keys) { Set-Item "env:$key" $settings[$key] }
    $ErrorActionPreference = 'Continue'
    $script:output = & powershell -NoProfile -ExecutionPolicy Bypass -File $script 2>&1 | Out-String
    return $LASTEXITCODE
}

function Check($what, $passed) {
    if ($passed) { return }
    Write-Host "FAILED: $what`n$output"
    $script:failures++
}

function Installed { & (Join-Path $bin 'murmur.exe') --version }

function Refuses($what, $code, $settings = @{}) {
    $before = Installed
    Check "${what}: it succeeded" ((Install $settings) -ne 0)
    Check "${what}: expected $code" ($output.Contains("error[$code]"))
    Check "${what}: the installed version changed" ((Installed) -eq $before)
    Check "${what}: files were left behind" (-not (Get-ChildItem $bin -Force -Filter '.murmur-install.*'))
}

$key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
$path = $key.GetValue('Path', $null, 'DoNotExpandEnvironmentNames')
try {
    Publish '0.1.0'
    Publish '0.2.0'
    Check 'first install' ((Install) -eq 0)
    Check 'first install: wrong version' ((Installed) -eq 'murmur 0.2.0')
    Check 'the installer talks about Tailscale' (-not $output.Contains('Tailscale'))
    Check 'the user was not told what is next' ($output.Contains('murmur setup'))
    Check 'the user was not told about PATH' ($output.Contains('is not on your PATH'))
    $now = "$($key.GetValue('Path', '', 'DoNotExpandEnvironmentNames'))"
    Check 'PATH was not changed' (($now -split ';') -contains $bin)
    Check 'second install' ((Install) -eq 0)
    $again = "$($key.GetValue('Path', '', 'DoNotExpandEnvironmentNames'))"
    Check 'PATH was changed twice' ($again -eq $now)

    $running = Start-Process (Join-Path $bin 'murmur.exe') 'wait' -PassThru -WindowStyle Hidden
    Check 'replace a running program' ((Install @{ MURMUR_VERSION = 'v0.1.0' }) -eq 0)
    Check 'replace a running program: wrong version' ((Installed) -eq 'murmur 0.1.0')
    $running | Stop-Process -Force

    Refuses 'plain http' 'install.address' @{ MURMUR_BASE_URL = 'http://example.com' }
    Refuses 'missing version' 'install.download' @{ MURMUR_VERSION = '9.9.9' }
    [IO.File]::AppendAllText("$latest\$name.zip", 'x')
    Refuses 'changed archive' 'install.checksum'
    Remove-Item "$latest\$name.zip"
    Refuses 'missing archive' 'install.download'
} finally {
    if ($null -eq $path) {
        $key.DeleteValue('Path', $false)
    } else {
        $key.SetValue('Path', $path, 'ExpandString')
    }
    $key.Dispose()
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
if ($failures) { Write-Host "$failures checks failed"; exit 1 }
Write-Host 'install.ps1: all checks passed'
