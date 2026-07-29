param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('Install', 'Uninstall')]
    [string] $Mode,

    [Parameter(Mandatory = $true)]
    [string] $Root,

    [string[]] $ProfilePaths,

    [switch] $SkipUserEnvironment
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

$beginMarker = '# >>> wsdk initialize >>>'
$endMarker = '# <<< wsdk initialize <<<'
$modulePath = Join-Path $Root 'shell\Wsdk.PowerShell.psm1'
$wsdkBin = Join-Path $Root 'bin'
$javaBin = Join-Path $Root 'candidates\java\current\bin'
$javaHome = Join-Path $Root 'candidates\java\current'
$mavenBin = Join-Path $Root 'candidates\maven\current\bin'
$mavenHome = Join-Path $Root 'candidates\maven\current'

if (-not $ProfilePaths) {
    $documents = [Environment]::GetFolderPath('MyDocuments')
    $ProfilePaths = @(
        (Join-Path $documents 'WindowsPowerShell\Microsoft.PowerShell_profile.ps1'),
        (Join-Path $documents 'PowerShell\Microsoft.PowerShell_profile.ps1')
    )
}

function Remove-WsdkProfileBlock([string] $Content) {
    $pattern = '(?ms)' + [regex]::Escape($beginMarker) + '\r?\n.*?' + [regex]::Escape($endMarker) + '\r?\n?'
    return [regex]::Replace($Content, $pattern, '')
}

function Update-WsdkProfile([string] $Path) {
    $encoding = [Text.UTF8Encoding]::new($false)
    $preambleLength = 0
    $content = if (Test-Path -LiteralPath $Path) {
        [byte[]] $bytes = [IO.File]::ReadAllBytes($Path)
        if ($bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF) {
            $encoding = [Text.UTF8Encoding]::new($true)
            $preambleLength = 3
        }
        elseif ($bytes.Length -ge 2 -and $bytes[0] -eq 0xFF -and $bytes[1] -eq 0xFE) {
            $encoding = [Text.UnicodeEncoding]::new($false, $true)
            $preambleLength = 2
        }
        elseif ($bytes.Length -ge 2 -and $bytes[0] -eq 0xFE -and $bytes[1] -eq 0xFF) {
            $encoding = [Text.UnicodeEncoding]::new($true, $true)
            $preambleLength = 2
        }
        $encoding.GetString($bytes, $preambleLength, $bytes.Length - $preambleLength)
    }
    else {
        ''
    }
    $withoutBlock = Remove-WsdkProfileBlock $content
    if ($Mode -eq 'Install') {
        $escapedModule = $modulePath.Replace("'", "''")
        $block = $beginMarker + "`r`nImport-Module '" + $escapedModule + "'`r`n" + $endMarker + "`r`n"
        if ($withoutBlock.Length -gt 0 -and -not $withoutBlock.EndsWith("`n")) {
            $withoutBlock += "`r`n"
        }
        $updated = $withoutBlock + $block
    }
    else {
        $updated = $withoutBlock
    }
    $parent = Split-Path -Parent $Path
    if (-not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Path $parent -Force | Out-Null
    }
    [byte[]] $outputBytes = @($encoding.GetPreamble()) + @($encoding.GetBytes($updated))
    [IO.File]::WriteAllBytes($Path, $outputBytes)
}

function Normalize-PathEntry([string] $Value) {
    return $Value.Trim().TrimEnd('\', '/').ToLowerInvariant()
}

foreach ($profilePath in $ProfilePaths) {
    Update-WsdkProfile $profilePath
}

if (-not $SkipUserEnvironment) {
    $existingPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $entries = @($existingPath -split ';' | Where-Object { $_ -ne '' })
    $owned = @((Normalize-PathEntry $wsdkBin), (Normalize-PathEntry $javaBin), (Normalize-PathEntry $mavenBin))
    $unowned = @($entries | Where-Object { (Normalize-PathEntry $_) -notin $owned })
    if ($Mode -eq 'Install') {
        $updatedPath = (@($wsdkBin, $javaBin, $mavenBin) + $unowned) -join ';'
        [Environment]::SetEnvironmentVariable('Path', $updatedPath, 'User')
        [Environment]::SetEnvironmentVariable('JAVA_HOME', $javaHome, 'User')
        [Environment]::SetEnvironmentVariable('MAVEN_HOME', $mavenHome, 'User')
        $policy = Get-ExecutionPolicy
        if ($policy -in @('Restricted', 'AllSigned')) {
            Write-Warning "PowerShell execution policy '$policy' may prevent the wsdk profile module from loading. wsdk did not change the policy."
        }
    }
    else {
        [Environment]::SetEnvironmentVariable('Path', ($unowned -join ';'), 'User')
        $existingJavaHome = [Environment]::GetEnvironmentVariable('JAVA_HOME', 'User')
        if ((Normalize-PathEntry $existingJavaHome) -eq (Normalize-PathEntry $javaHome)) {
            [Environment]::SetEnvironmentVariable('JAVA_HOME', $null, 'User')
        }
        $existingMavenHome = [Environment]::GetEnvironmentVariable('MAVEN_HOME', 'User')
        if ((Normalize-PathEntry $existingMavenHome) -eq (Normalize-PathEntry $mavenHome)) {
            [Environment]::SetEnvironmentVariable('MAVEN_HOME', $null, 'User')
        }
    }
}

Write-Output 'Open a new PowerShell terminal to use the updated wsdk integration.'
