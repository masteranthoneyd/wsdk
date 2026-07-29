[CmdletBinding()]
param(
    [string] $IsccPath,
    [switch] $RunTests
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

$repoRoot = $PSScriptRoot
$target = 'x86_64-pc-windows-msvc'
$manifest = Join-Path $repoRoot 'Cargo.toml'
$installerScript = Join-Path $repoRoot 'installer\wsdk.iss'

function Invoke-NativeCommand {
    param(
        [Parameter(Mandatory = $true)]
        [string] $FilePath,

        [Parameter(ValueFromRemainingArguments = $true)]
        [string[]] $ArgumentList
    )

    & $FilePath @ArgumentList
    if ($LASTEXITCODE -ne 0) {
        throw "Command failed with exit code $LASTEXITCODE`: $FilePath $($ArgumentList -join ' ')"
    }
}

function Find-Iscc {
    param([string] $RequestedPath)

    if ($RequestedPath) {
        if (-not (Test-Path -LiteralPath $RequestedPath -PathType Leaf)) {
            throw "Inno Setup compiler was not found: $RequestedPath"
        }
        return (Resolve-Path -LiteralPath $RequestedPath).Path
    }

    $command = Get-Command 'ISCC.exe' -ErrorAction SilentlyContinue
    if ($command) {
        return $command.Source
    }

    $candidates = @(
        (Join-Path $env:ProgramFiles 'Inno Setup 7\ISCC.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 7\ISCC.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
    )
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return $candidate
        }
    }

    throw @'
Inno Setup 6 or 7 was not found. Install it from https://jrsoftware.org/isdl.php,
or pass its compiler explicitly: .\build.ps1 -IsccPath 'C:\path\to\ISCC.exe'
'@
}

Push-Location $repoRoot
try {
    $metadata = Invoke-NativeCommand -FilePath 'cargo' -ArgumentList @('metadata', '--no-deps', '--format-version', '1')
    $package = ($metadata | ConvertFrom-Json).packages | Where-Object { $_.name -eq 'wsdk' } | Select-Object -First 1
    if (-not $package) {
        throw "The wsdk package was not found in $manifest"
    }

    if ($RunTests) {
        Write-Host 'Running Rust tests...'
        Invoke-NativeCommand -FilePath 'cargo' -ArgumentList @('test', '--all-targets')

        Write-Host 'Running PowerShell integration tests...'
        Invoke-NativeCommand -FilePath 'powershell.exe' -ArgumentList @(
            '-NoProfile',
            '-ExecutionPolicy', 'Bypass',
            '-File', (Join-Path $repoRoot 'tests\powershell\Run-Tests.ps1')
        )
    }

    Write-Host "Building wsdk $($package.version) for $target..."
    Invoke-NativeCommand -FilePath 'cargo' -ArgumentList @('build', '--release', '--target', $target)

    $executable = Join-Path $repoRoot "target\$target\release\wsdk.exe"
    if (-not (Test-Path -LiteralPath $executable -PathType Leaf)) {
        throw "Release executable was not generated: $executable"
    }
    Invoke-NativeCommand -FilePath $executable -ArgumentList @('version')

    $compiler = Find-Iscc -RequestedPath $IsccPath
    Write-Host "Building installer with $compiler..."
    Invoke-NativeCommand -FilePath $compiler -ArgumentList @($installerScript)

    $installer = Join-Path $repoRoot "installer\output\wsdk-setup-$($package.version)-x64.exe"
    if (-not (Test-Path -LiteralPath $installer -PathType Leaf)) {
        throw "Installer was not generated: $installer"
    }

    Write-Host ''
    Write-Host 'Build completed.'
    Get-Item -LiteralPath $executable, $installer |
        Select-Object FullName, Length, LastWriteTime |
        Format-Table -AutoSize
    Get-FileHash -LiteralPath $executable, $installer -Algorithm SHA256 |
        Select-Object Hash, Path |
        Format-Table -AutoSize
}
finally {
    Pop-Location
}
