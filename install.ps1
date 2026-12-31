# Installs the `protobench` command on Windows, with no administrator asked
# for. In PowerShell:
#
#     irm https://github.com/3dneweraai/protobench/releases/latest/download/install.ps1 | iex
#
# It fetches the newest release, checks it against the checksums published
# with it, puts `protobench.exe` in %LOCALAPPDATA%\Programs\protobench, adds
# that folder to your PATH, and gets a compiler for firmware if there is none
# here (`protobench doctor --fix`).
#
#     $env:PROTOBENCH_NO_COMPILER = '1'       Leaves the compiler for later.
#     $env:PROTOBENCH_VERSION = 'v0.1.0'      Installs that release, and not the newest.
#     $env:PROTOBENCH_INSTALL_DIR = '...'      Puts the command in that folder.
#     $env:PROTOBENCH_RELEASES = '...'         Fetches from another address than GitHub's.
#
# The checksum tells that what arrived is what was published. It does not
# tell who published it: that is whoever can publish a release there.

# In a function, so that a script that arrived in part does nothing, and so
# that stopping it does not close the window it was pasted into.
function Install-Protobench {
    $ErrorActionPreference = 'Stop'
    # Windows PowerShell draws a bar for every download, and is slow at it.
    $ProgressPreference = 'SilentlyContinue'
    # And asks for it by name to speak the TLS that GitHub speaks.
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $source = 'https://github.com/3dneweraai/protobench'
    $releases = $env:PROTOBENCH_RELEASES
    if (-not $releases) { $releases = "$source/releases" }
    $version = $env:PROTOBENCH_VERSION
    if (-not $version) { $version = 'latest' }
    $folder = $env:PROTOBENCH_INSTALL_DIR
    if (-not $folder) { $folder = Join-Path (Join-Path $env:LOCALAPPDATA 'Programs') 'protobench' }

    # The one release for Windows is for 64 bits, which a Windows on ARM runs
    # too. PROCESSOR_ARCHITEW6432 is set in a 32-bit PowerShell on 64 bits.
    $chip = $env:PROCESSOR_ARCHITEW6432
    if (-not $chip) { $chip = $env:PROCESSOR_ARCHITECTURE }
    if ($chip -and $chip -ne 'AMD64' -and $chip -ne 'ARM64') {
        throw "there is no release for this computer ($chip). With Rust installed, build it: cargo install --locked --git $source protobench"
    }

    $name = 'protobench-x86_64-pc-windows-msvc'
    $file = "$name.zip"
    if ($version -eq 'latest') { $from = "$releases/latest/download" } else { $from = "$releases/download/$version" }

    $why = ''
    $work = Join-Path ([IO.Path]::GetTempPath()) ("protobench-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $work | Out-Null
    try {
        Write-Host "Fetching $from/$file"
        $archive = Join-Path $work $file
        $sums = Join-Path $work 'SHA256SUMS'
        foreach ($fetched in @(@($file, $archive), @('SHA256SUMS', $sums))) {
            try { Invoke-WebRequest -UseBasicParsing -Uri "$from/$($fetched[0])" -OutFile $fetched[1] }
            catch { throw "$from/$($fetched[0]) could not be fetched: $($_.Exception.Message)" }
        }

        $expected = $null
        foreach ($line in Get-Content $sums) {
            $words = -split $line
            if ($words.Count -eq 2 -and $words[1].TrimStart('*') -eq $file) { $expected = $words[0] }
        }
        if (-not $expected) { throw "SHA256SUMS does not have $file in it" }
        $got = (Get-FileHash -Algorithm SHA256 -Path $archive).Hash
        if ($got -ne $expected) {
            throw "$file is not the file that was published: its SHA-256 is $($got.ToLower()), and not $expected. Nothing was installed."
        }

        Expand-Archive -Path $archive -DestinationPath $work
        New-Item -ItemType Directory -Force -Path $folder | Out-Null
        $program = Join-Path $folder 'protobench.exe'
        # Beside the one that is there, and seen to start before it takes its
        # place: one that works is not lost to one that does not.
        $new = Join-Path $folder 'protobench.new.exe'
        Copy-Item -Force (Join-Path (Join-Path $work $name) 'protobench.exe') $new
        $said = $null
        try { $said = & $new --version } catch { $why = $_.Exception.Message }
        if (-not $said) {
            Remove-Item -Force $new -ErrorAction SilentlyContinue
            throw "protobench does not start on this computer, and nothing was changed on it. $why
It is not signed. Where Smart App Control is on, Windows starts no program it does not know: Windows Security, App & browser control, says whether it is.
With Rust installed, build it here: cargo install --locked --git $source protobench"
        }
        # Windows does not write over a program that is running, and lets it
        # be moved aside. One that was left so by the last update goes now.
        Get-ChildItem -Path $folder -Filter 'protobench.exe.old*' | Remove-Item -Force -ErrorAction SilentlyContinue
        if (Test-Path $program) {
            $old = "$program.old" + [Guid]::NewGuid().ToString('N').Substring(0, 8)
            Move-Item -Force $program $old
        }
        Move-Item -Force $new $program
        Get-ChildItem -Path $folder -Filter 'protobench.exe.old*' | Remove-Item -Force -ErrorAction SilentlyContinue
    }
    finally {
        Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
    }

    Write-Host "Installed $said in $folder"

    # For the terminals opened from now on, and for this one. It is read and
    # written as it is kept, with the names of folders that are in it.
    $environment = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
    $kept = [string]$environment.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    if (($kept -split ';') -notcontains $folder) {
        $environment.SetValue('Path', ($kept.TrimEnd(';') + ';' + $folder).TrimStart(';'), [Microsoft.Win32.RegistryValueKind]::ExpandString)
        # Setting any name, and here one that is not there, tells the programs
        # that are open to read them again.
        [Environment]::SetEnvironmentVariable('PROTOBENCH_NOT_THERE', $null, 'User')
        Write-Host "Added $folder to your PATH: a terminal opened from now on finds protobench by its name."
    }
    $environment.Close()
    if (($env:Path -split ';') -notcontains $folder) { $env:Path = "$env:Path;$folder" }

    Write-Host ''
    if ($env:PROTOBENCH_NO_COMPILER) { & $program doctor } else { & $program doctor --fix }
    Write-Host ''
    Write-Host 'To open the window: protobench'
    # The doctor says what is missing; the command is installed either way.
    $global:LASTEXITCODE = 0
}

Install-Protobench
