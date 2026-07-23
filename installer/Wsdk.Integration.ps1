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
    $content = if (Test-Path -LiteralPath $Path) {
        [IO.File]::ReadAllText($Path)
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
    [IO.File]::WriteAllText($Path, $updated, [Text.UTF8Encoding]::new($false))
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
    $owned = @((Normalize-PathEntry $wsdkBin), (Normalize-PathEntry $javaBin))
    $unowned = @($entries | Where-Object { (Normalize-PathEntry $_) -notin $owned })
    if ($Mode -eq 'Install') {
        $updatedPath = (@($wsdkBin, $javaBin) + $unowned) -join ';'
        [Environment]::SetEnvironmentVariable('Path', $updatedPath, 'User')
        [Environment]::SetEnvironmentVariable('JAVA_HOME', $javaHome, 'User')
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
    }
}

Write-Output 'Open a new PowerShell terminal to use the updated wsdk integration.'
