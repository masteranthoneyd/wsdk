param(
    [Parameter(Mandatory = $true)]
    [string] $WsdkExecutable,
    [string] $First = 'temurin-21',
    [string] $Second = 'microsoft-17'
)

$ErrorActionPreference = 'Stop'

function Invoke-Wsdk([string[]] $Arguments) {
    & $WsdkExecutable @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "wsdk failed ($LASTEXITCODE): $($Arguments -join ' ')"
    }
}

Invoke-Wsdk @('install', 'java', $First)
Invoke-Wsdk @('current', 'java')
& java -version
if ($LASTEXITCODE -ne 0) { throw 'java -version failed after first installation.' }

Invoke-Wsdk @('install', 'java', $Second)
Invoke-Wsdk @('use', 'java', $Second)
Invoke-Wsdk @('default', 'java', $Second)

& $WsdkExecutable uninstall java $Second
if ($LASTEXITCODE -eq 0) { throw 'Uninstalling the default JDK was not refused.' }

Invoke-Wsdk @('default', 'java', $First)
Invoke-Wsdk @('uninstall', 'java', $Second)
Write-Output 'wsdk clean-account acceptance flow passed.'
