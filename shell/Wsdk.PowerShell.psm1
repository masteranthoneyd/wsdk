Set-StrictMode -Version 2.0

function Get-WsdkExecutable {
    if ($env:WSDK_EXECUTABLE) {
        return $env:WSDK_EXECUTABLE
    }
    return [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\bin\wsdk.exe'))
}

function Assert-WsdkEnvironmentDelta {
    param([Parameter(Mandatory = $true)] $Delta)

    $topLevel = @($Delta.PSObject.Properties.Name)
    if ($topLevel.Count -ne 1 -or $topLevel[0] -ne 'set') {
        throw 'wsdk returned an invalid environment delta.'
    }
    if ($null -eq $Delta.set) {
        throw 'wsdk returned an invalid environment delta.'
    }
    $names = @($Delta.set.PSObject.Properties.Name | Sort-Object)
    $isJava = $names.Count -eq 2 -and $names[0] -eq 'JAVA_HOME' -and $names[1] -eq 'PATH'
    $isMaven = $names.Count -eq 2 -and $names[0] -eq 'MAVEN_HOME' -and $names[1] -eq 'PATH'
    if (-not ($isJava -or $isMaven)) {
        throw 'wsdk returned unsupported environment assignments.'
    }
    foreach ($name in $names) {
        if ($Delta.set.$name -isnot [string]) {
            throw "wsdk returned a non-string value for $name."
        }
    }
}

function Set-WsdkProcessEnvironment {
    param([Parameter(Mandatory = $true)] $Delta)

    Assert-WsdkEnvironmentDelta -Delta $Delta
    $names = @($Delta.set.PSObject.Properties.Name)
    if ($names -contains 'JAVA_HOME') {
        [Environment]::SetEnvironmentVariable('JAVA_HOME', $Delta.set.JAVA_HOME, 'Process')
    }
    if ($names -contains 'MAVEN_HOME') {
        [Environment]::SetEnvironmentVariable('MAVEN_HOME', $Delta.set.MAVEN_HOME, 'Process')
    }
    [Environment]::SetEnvironmentVariable('PATH', $Delta.set.PATH, 'Process')
}

function global:wsdk {
    [CmdletBinding(PositionalBinding = $false)]
    param(
        [Parameter(ValueFromRemainingArguments = $true)]
        [string[]] $ArgumentList
    )

    $executable = Get-WsdkExecutable
    if ($ArgumentList.Count -gt 1 -and $ArgumentList[0] -in @('use', 'default') -and $ArgumentList[1] -in @('java', 'maven')) {
        $nativeArguments = @($ArgumentList) + '--env-json'
        $output = @(& $executable @nativeArguments)
        $exitCode = $LASTEXITCODE
        if ($exitCode -ne 0) {
            return
        }
        try {
            $delta = ($output -join [Environment]::NewLine) | ConvertFrom-Json -ErrorAction Stop
        }
        catch {
            throw 'wsdk returned invalid environment JSON.'
        }
        Set-WsdkProcessEnvironment -Delta $delta
        return
    }

    if ($ArgumentList.Count -eq 3 -and $ArgumentList[0] -eq 'install' -and $ArgumentList[1] -eq 'maven') {
        & $executable @ArgumentList
        $exitCode = $LASTEXITCODE
        if ($exitCode -ne 0 -or $env:MAVEN_HOME) {
            return
        }
        try {
            $deltaOutput = @(& $executable current maven --env-json)
            if ($LASTEXITCODE -ne 0) {
                throw 'wsdk could not resolve the default Maven environment.'
            }
            $delta = ($deltaOutput -join [Environment]::NewLine) | ConvertFrom-Json -ErrorAction Stop
        }
        catch {
            throw 'wsdk returned invalid Maven environment JSON.'
        }
        Set-WsdkProcessEnvironment -Delta $delta
        return
    }

    & $executable @ArgumentList
}

Export-ModuleMember -Function wsdk
