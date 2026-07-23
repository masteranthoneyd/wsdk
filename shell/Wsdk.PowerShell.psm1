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
    if ($names.Count -ne 2 -or $names[0] -ne 'JAVA_HOME' -or $names[1] -ne 'PATH') {
        throw 'wsdk returned unsupported environment assignments.'
    }
    foreach ($name in $names) {
        if ($Delta.set.$name -isnot [string]) {
            throw "wsdk returned a non-string value for $name."
        }
    }
}

function global:wsdk {
    [CmdletBinding(PositionalBinding = $false)]
    param(
        [Parameter(ValueFromRemainingArguments = $true)]
        [string[]] $ArgumentList
    )

    $executable = Get-WsdkExecutable
    if ($ArgumentList.Count -gt 0 -and $ArgumentList[0] -in @('use', 'default')) {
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
        Assert-WsdkEnvironmentDelta -Delta $delta
        [Environment]::SetEnvironmentVariable('JAVA_HOME', $delta.set.JAVA_HOME, 'Process')
        [Environment]::SetEnvironmentVariable('PATH', $delta.set.PATH, 'Process')
        return
    }

    & $executable @ArgumentList
}

Export-ModuleMember -Function wsdk
