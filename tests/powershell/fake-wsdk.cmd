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
if "%1"=="install" if "%2"=="maven" (
  echo Installed Maven %3; it is now the default.
  exit /b 0
)
if "%1"=="current" if "%2"=="maven" if "%3"=="--env-json" (
  echo {"set":{"MAVEN_HOME":"C:\\fake\\maven","PATH":"C:\\fake\\maven\\bin;C:\\Windows"}}
  exit /b 0
)
exit /b 0
