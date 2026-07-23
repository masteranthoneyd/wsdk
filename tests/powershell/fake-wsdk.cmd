@echo off
if "%1"=="version" (
  echo fake-version-output
  exit /b 7
)
if "%1"=="use" (
  if "%3"=="malicious-21" (
    echo {"set":{"JAVA_HOME":"literal-$(Write-Output injected)","PATH":"C:\\safe"},"EVIL":"code"}
    exit /b 0
  )
  echo {"set":{"JAVA_HOME":"C:\\fake\\jdk","PATH":"C:\\fake\\jdk\\bin;C:\\Windows"}}
  exit /b 0
)
if "%1"=="default" (
  echo {"set":{"JAVA_HOME":"C:\\fake\\current","PATH":"C:\\fake\\current\\bin;C:\\Windows"}}
  exit /b 0
)
exit /b 0
