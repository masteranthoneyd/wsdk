$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

function Assert-Equal($Expected, $Actual, [string] $Message) {
    if ($Expected -ne $Actual) {
        throw "$Message Expected '$Expected', received '$Actual'."
    }
}

$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$module = Join-Path $repoRoot 'shell\Wsdk.PowerShell.psm1'
$fake = Join-Path $PSScriptRoot 'fake-wsdk.cmd'
$oldExecutable = $env:WSDK_EXECUTABLE
$oldJavaHome = $env:JAVA_HOME
$oldMavenHome = $env:MAVEN_HOME
$oldPath = $env:PATH
$testRoot = Join-Path ([IO.Path]::GetTempPath()) ('wsdk-tests-' + [guid]::NewGuid().ToString('N'))

try {
    $env:WSDK_EXECUTABLE = $fake
    Import-Module $module -Force

    $ordinary = @(& wsdk version)
    Assert-Equal 'fake-version-output' ($ordinary -join '') 'Ordinary output was not preserved.'
    Assert-Equal 7 $LASTEXITCODE 'Ordinary exit code was not preserved.'

    $useOutput = @(& wsdk use java temurin-21)
    Assert-Equal 0 $useOutput.Count 'use leaked environment JSON to output.'
    Assert-Equal 'C:\fake\jdk' $env:JAVA_HOME 'use did not apply JAVA_HOME.'
    Assert-Equal 'C:\fake\jdk\bin;C:\Windows' $env:PATH 'use did not apply PATH.'

    $defaultOutput = @(& wsdk default java temurin-21)
    Assert-Equal 0 $defaultOutput.Count 'default leaked environment JSON to output.'
    Assert-Equal 'C:\fake\current' $env:JAVA_HOME 'default did not apply stable current JAVA_HOME.'

    $env:MAVEN_HOME = $null
    $installMavenOutput = @(& wsdk install maven 3.9)
    Assert-Equal 'Installed Maven 3.9; it is now the default.' ($installMavenOutput -join '') 'Maven install output was not preserved.'
    Assert-Equal 'C:\fake\maven' $env:MAVEN_HOME 'First Maven install did not apply MAVEN_HOME.'
    Assert-Equal 'C:\fake\maven\bin;C:\Windows' $env:PATH 'First Maven install did not apply Maven bin to PATH.'

    $rejected = $false
    try {
        & wsdk use java malicious-21
    }
    catch {
        $rejected = $true
    }
    Assert-Equal $true $rejected 'An environment delta with extra keys was accepted.'
    Assert-Equal 'C:\fake\current' $env:JAVA_HOME 'Rejected JSON changed the environment.'

    $integration = Join-Path $repoRoot 'installer\Wsdk.Integration.ps1'
    $integrationRoot = Join-Path $testRoot '.wsdk'
    $profileOne = Join-Path $testRoot 'WindowsPowerShell\profile.ps1'
    $profileTwo = Join-Path $testRoot 'PowerShell\profile.ps1'
    New-Item -ItemType Directory -Path (Split-Path -Parent $profileOne) -Force | Out-Null
    [IO.File]::WriteAllText($profileOne, "# user content`r`n", [Text.UnicodeEncoding]::new($false, $true))
    $originalBom = @([IO.File]::ReadAllBytes($profileOne) | Select-Object -First 2)
    & $integration -Mode Install -Root $integrationRoot -ProfilePaths @($profileOne, $profileTwo) -SkipUserEnvironment
    & $integration -Mode Install -Root $integrationRoot -ProfilePaths @($profileOne, $profileTwo) -SkipUserEnvironment
    Assert-Equal 1 ([regex]::Matches((Get-Content -Raw $profileOne), '# >>> wsdk initialize >>>').Count) 'Profile block was duplicated.'
    Assert-Equal ($originalBom -join ',') (@([IO.File]::ReadAllBytes($profileOne) | Select-Object -First 2) -join ',') 'Profile BOM changed during install.'
    Assert-Equal $true (Test-Path -LiteralPath $profileTwo) 'Missing profile was not created.'
    & $integration -Mode Uninstall -Root $integrationRoot -ProfilePaths @($profileOne, $profileTwo) -SkipUserEnvironment
    & $integration -Mode Uninstall -Root $integrationRoot -ProfilePaths @($profileOne, $profileTwo) -SkipUserEnvironment
    Assert-Equal "# user content`r`n" (Get-Content -Raw $profileOne) 'Uninstall changed unrelated profile content.'
    Assert-Equal ($originalBom -join ',') (@([IO.File]::ReadAllBytes($profileOne) | Select-Object -First 2) -join ',') 'Profile BOM changed during uninstall.'

    Write-Output 'PowerShell module and profile tests passed (9 scenarios).'
}
finally {
    $env:WSDK_EXECUTABLE = $oldExecutable
    $env:JAVA_HOME = $oldJavaHome
    $env:MAVEN_HOME = $oldMavenHome
    $env:PATH = $oldPath
    Remove-Module Wsdk.PowerShell -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $testRoot) {
        Remove-Item -LiteralPath $testRoot -Recurse -Force
    }
}
