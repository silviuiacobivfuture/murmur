# Installs murmur on Windows. The releases page shows the command:
#   irm <address of this file> | iex
#
# Settings, as environment variables:
#   MURMUR_VERSION   a version such as 0.2.0 [default: the latest]
#   MURMUR_BIN       the folder for the program
#                    [default: %LOCALAPPDATA%\Programs\murmur]
#   MURMUR_NO_SETUP  set to 1 to only install, without starting setup
#
# It needs no administrator. It changes nothing outside that folder, except that
# it adds the folder to your own PATH, and says so.
#
# The download comes over HTTPS and must match its published checksum. If
# minisign is installed, the signature of the checksums is checked as well.

function Install-Murmur {
    # Local to this function, so a session that runs it through iex keeps its own.
    $ErrorActionPreference = 'Stop'
    # The progress bar makes downloads many times slower in Windows PowerShell.
    $ProgressPreference = 'SilentlyContinue'

    # Without a key, no signature is checked.
    $Repository = 'silviuiacobivfuture/murmur'
    $PublicKey = 'RWSyy94YEqK7ZaHuxy2W7BIJSAz7RujQVS2+YPm9JLaWyKiNJDVbXKbM'

    $target = 'x86_64-pc-windows-msvc'
    $archive = "murmur-$target.zip"
    $base = $env:MURMUR_BASE_URL
    if (-not $base) { $base = "https://github.com/$Repository/releases" }
    $wanted = "$env:MURMUR_VERSION" -replace '^v', ''

    function Fail($code, $what, $why, $fix) {
        $failure = New-Object System.Exception "error[$code]: $what`n  why: $why`n  fix: $fix"
        $failure.Data['murmur'] = $true
        throw $failure
    }

    function Test-System {
        if ($PSVersionTable.PSVersion.Major -ge 6 -and -not $IsWindows) {
            Fail 'install.system' 'this installer is for Windows' 'this is another system' `
                'on Linux and macOS, run install.sh'
        }
        # A 32-bit PowerShell reports itself in the first and Windows in the second.
        $machine = $env:PROCESSOR_ARCHITEW6432
        if (-not $machine) { $machine = $env:PROCESSOR_ARCHITECTURE }
        if ($machine -ne 'AMD64') {
            Fail 'install.processor' 'murmur has no build for this processor' `
                "it is $machine; the build for Windows is for x86_64" 'build murmur from source'
        }
        if ($base -notlike 'https://*' -and $base -notlike 'file://*') {
            Fail 'install.address' "$base is not a safe address" `
                'murmur is only downloaded over HTTPS' 'use an address that starts with https://'
        }
    }

    function Get-File($name) {
        $to = Join-Path $folder $name
        try {
            if ($from -like 'file://*') {
                Copy-Item -LiteralPath ([Uri]"$from/$name").LocalPath -Destination $to
            } else {
                Invoke-WebRequest -UseBasicParsing -Uri "$from/$name" -OutFile $to
            }
        } catch {
            Fail 'install.download' "$name could not be downloaded" `
                "it was requested from $from ($($_.Exception.Message))" `
                'check the connection and the version, then try again'
        }
        return $to
    }

    # Without minisign or a key this proves nothing more than HTTPS does, and the
    # last message says so.
    function Test-Signature($sums) {
        if (-not $PublicKey) { return $false }
        if (-not (Get-Command minisign -CommandType Application -ErrorAction SilentlyContinue)) {
            return $false
        }
        $signature = Get-File 'SHA256SUMS.minisig'
        # Windows PowerShell turns what a program writes to stderr into errors.
        $ErrorActionPreference = 'Continue'
        $signed = "$(& minisign -VQ -P $PublicKey -m $sums -x $signature 2>$null)".Trim()
        $refused = $LASTEXITCODE -ne 0
        $ErrorActionPreference = 'Stop'
        $later = 'try again later, and report it if it repeats'
        if ($refused) {
            Fail 'install.signature' `
                "the release is not signed by murmur's key, so nothing was installed" `
                'minisign refused the signature' $later
        }
        if ($signed -notlike 'murmur v*') {
            Fail 'install.signature' 'the signature does not belong to a murmur release' `
                'it was made for something else' $later
        }
        if ($wanted -and $signed -cne "murmur v$wanted") {
            Fail 'install.version' `
                "murmur $wanted was requested, but the download is $($signed.Substring(8))" `
                'the signature belongs to another release' $later
        }
        return $true
    }

    function Test-Checksum($sums, $file) {
        $expected = @(Get-Content -LiteralPath $sums | ForEach-Object {
                $sum, $name = $_ -split '\s+\*?', 2
                if ($name -ceq $archive) { $sum }
            })
        $actual = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
        if ($expected.Count -ne 1 -or $expected[0] -ne $actual) {
            Fail 'install.checksum' 'the download is damaged, so nothing was installed' `
                'its checksum is not the published one' 'run the installer again'
        }
    }

    # Takes out only the program, to a path chosen here.
    function Expand-Program($file, $to) {
        try {
            Add-Type -AssemblyName System.IO.Compression.FileSystem
            $zip = [IO.Compression.ZipFile]::OpenRead($file)
            try {
                $entry = $zip.Entries |
                    Where-Object { ($_.FullName -replace '\\', '/') -ceq "murmur-$target/murmur.exe" } |
                    Select-Object -First 1
                if (-not $entry) { throw 'it has no murmur.exe' }
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $to)
            } finally {
                $zip.Dispose()
            }
        } catch {
            Fail 'install.archive' 'the download could not be unpacked' $_.Exception.Message `
                'check the free space, then try again'
        }
    }

    # Windows cannot replace a program that is running, but it can rename it.
    function Move-Program($new, $program) {
        $aside = $null
        try {
            if (Test-Path -LiteralPath $program -PathType Container) { throw 'it is a folder' }
            if (Test-Path -LiteralPath $program) {
                $aside = "$program.$([IO.Path]::GetRandomFileName()).old"
                [IO.File]::Move($program, $aside)
            }
            [IO.File]::Move($new, $program)
        } catch {
            $reason = $_.Exception.Message
            if ($aside -and (Test-Path -LiteralPath $aside) -and -not (Test-Path -LiteralPath $program)) {
                [IO.File]::Move($aside, $program)
            }
            Fail 'install.folder' "$program could not be replaced" $reason `
                'close murmur, or set MURMUR_BIN to another folder'
        }
        # Copies that were still running last time can be removed now.
        Get-ChildItem -LiteralPath $bin -Filter 'murmur.exe.*.old' |
            Remove-Item -Force -ErrorAction SilentlyContinue
    }

    function Add-ToPath {
        $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
        try {
            # Read as written, since saving the expanded text would freeze its variables.
            $path = "$($key.GetValue('Path', '', 'DoNotExpandEnvironmentNames'))"
            $entries = $path -split ';' | Where-Object { $_ }
            $known = $entries | ForEach-Object {
                [Environment]::ExpandEnvironmentVariables($_).TrimEnd('\')
            }
            if ($known -notcontains $bin.TrimEnd('\')) {
                Write-Host ''
                Write-Host "$bin is not on your PATH, and Claude Code needs to find murmur there."
                Write-Host '  Adding it to your own PATH now. Terminals that are already open do not see it.'
                Write-Host '  To undo it, search Windows for: environment variables'
                $key.SetValue('Path', ((@($entries) + $bin) -join ';'), 'ExpandString')
                # Changing any variable this way tells running programs to look again.
                [Environment]::SetEnvironmentVariable('MURMUR_PATH_CHANGED', '1', 'User')
                [Environment]::SetEnvironmentVariable('MURMUR_PATH_CHANGED', $null, 'User')
            }
        } catch {
            Write-Host "  That did not work ($($_.Exception.Message)). Please add the folder yourself."
        } finally {
            $key.Dispose()
        }
        if (($env:Path -split ';') -notcontains $bin) { $env:Path = "$env:Path;$bin" }
    }

    Test-System
    # Old versions of Windows PowerShell do not offer this by themselves.
    [Net.ServicePointManager]::SecurityProtocol =
        [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $bin = $env:MURMUR_BIN
    if (-not $bin) { $bin = Join-Path $env:LOCALAPPDATA 'Programs\murmur' }
    $bin = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($bin)
    $from = if ($wanted) { "$base/download/v$wanted" } else { "$base/latest/download" }

    # Beside the target, so that the last step is a rename and cannot half finish.
    $folder = Join-Path $bin ".murmur-install.$([IO.Path]::GetRandomFileName())"
    try {
        New-Item -ItemType Directory -Force -Path $folder | Out-Null
    } catch {
        Fail 'install.folder' "$bin is not writable" $_.Exception.Message `
            'set MURMUR_BIN to a folder of yours'
    }
    try {
        Write-Host "Downloading murmur for $target"
        $sums = Get-File 'SHA256SUMS'
        $signed = Test-Signature $sums
        $file = Get-File $archive
        Test-Checksum $sums $file
        $new = Join-Path $folder 'murmur.exe'
        Expand-Program $file $new
        $version = $null
        try { $version = & $new --version } catch { $version = $null }
        if ($LASTEXITCODE -ne 0 -or -not $version) {
            Fail 'install.run' 'the program does not run on this system' `
                'it was downloaded and checked, but did not start' `
                'report this, with the output of: cmd /c ver'
        }
        $program = Join-Path $bin 'murmur.exe'
        Move-Program $new $program
    } finally {
        Remove-Item -LiteralPath $folder -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host "Installed $version as $program"
    if ($signed) {
        Write-Host 'Its signature and checksum are correct.'
    } else {
        Write-Host 'Its checksum is correct. The signature was not checked.'
    }
    Add-ToPath

    $tailscale = (Get-Command tailscale -ErrorAction SilentlyContinue) -or
        (Test-Path "$env:ProgramFiles\Tailscale\tailscale.exe")
    if (-not $tailscale) {
        Write-Host ''
        Write-Host 'Tailscale is not installed yet, and murmur needs it to reach your other machines.'
        Write-Host '  Get it from https://tailscale.com/download and sign in, then run: murmur setup'
    }
    Write-Host ''
    if ($env:MURMUR_NO_SETUP -ne '1' -and $tailscale -and -not [Console]::IsInputRedirected) {
        & $program setup
    } else {
        Write-Host 'Next: murmur setup'
    }
}

# Everything is in functions, so a download that stops halfway runs nothing.
# "exit" would close the window of someone who used iex, so only a file uses it.
try {
    Install-Murmur
} catch {
    if (-not $_.Exception.Data['murmur']) { throw }
    [Console]::Error.WriteLine($_.Exception.Message)
    if ($PSCommandPath) { exit 1 }
}
