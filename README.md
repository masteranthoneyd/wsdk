<p align="center">
  <img src="./assets/readme/hero.svg" width="100%" alt="wsdk：在 Windows PowerShell 中安装、切换并固定 Java 与 Maven">
</p>

<p align="center">
  <a href="https://github.com/masteranthoneyd/wsdk/releases"><img src="https://img.shields.io/github/v/release/masteranthoneyd/wsdk?style=flat-square&label=release&color=238636" alt="最新版本"></a>
  <a href="https://github.com/masteranthoneyd/wsdk/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/masteranthoneyd/wsdk/ci.yml?branch=master&style=flat-square&label=Windows%20CI" alt="Windows CI 状态"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0078D4?style=flat-square" alt="支持 Windows 10 和 Windows 11">
  <img src="https://img.shields.io/badge/license-MIT-8b949e?style=flat-square" alt="MIT License">
</p>

`wsdk` 是一个原生 Windows SDK 版本管理器。它在每个用户自己的目录中管理 Java 和 Maven，让你在 PowerShell 中临时切换当前会话，或通过稳定的 `current` Directory Junction 设置系统默认版本。

不需要预装 JDK/JRE，不需要管理员权限，也不会静默升级已经安装的版本。

## 30 秒上手

从 [Releases](https://github.com/masteranthoneyd/wsdk/releases) 下载 `wsdk-setup-<version>-x64.exe` 并运行，然后重新打开 PowerShell：

```powershell
# 查看可安装版本
wsdk list java

# 安装 JDK；第一个安装的版本会自动成为默认版本
wsdk install java temurin-21

# 验证当前会话与默认版本
wsdk current java
java -version
```

Maven 使用相同的工作流：

```powershell
wsdk list maven
wsdk install maven 3.9
wsdk current maven
mvn -version
```

## 两种切换方式

`use` 和 `default` 的作用范围不同。这个区别是 wsdk 的核心语义。

| 命令 | 作用范围 | 修改内容 | 适用场景 |
| --- | --- | --- | --- |
| `wsdk use java microsoft-17` | 当前 PowerShell 进程 | 当前会话的 `JAVA_HOME` 与 `PATH` | 临时测试、构建特定项目 |
| `wsdk default java temurin-21` | 当前用户的后续终端 | `current` Junction，并同步当前会话 | 设置日常默认版本 |

`use` 不会修改用户环境变量、默认 Junction 或其他已打开的终端。`default` 切换稳定的 `current` 路径；已经运行的 IDEA、Maven、Gradle 或守护进程仍可能需要重启。

```powershell
# 仅在当前窗口使用 Microsoft OpenJDK 17
wsdk use java microsoft-17

# 将 Temurin 21 设为用户默认 JDK
wsdk default java temurin-21

# 查看当前会话与默认值
wsdk current java
```

Java 与 Maven 各自维护独立的默认版本：

```text
%USERPROFILE%\.wsdk\candidates\java\current
%USERPROFILE%\.wsdk\candidates\maven\current
```

## 命令速查

```powershell
wsdk list <java|maven>
wsdk install <java|maven> <selector>
wsdk use <java|maven> <selector>
wsdk default <java|maven> <selector>
wsdk current <java|maven>
wsdk uninstall <java|maven> <selector>
wsdk version
wsdk help
```

Java selector 使用 `<distribution-id>-<java-major>` 格式，例如 `temurin-21`、`microsoft-17` 与 `graalvm-community-21`。Maven selector 使用主次版本，例如 `3.9`。

```text
Selector              Version    Status
graalvm-community-21  21.0.8+9   available
microsoft-17          17.0.12+7  installed
temurin-21            21.0.8+9   installed, default
```

支持以下 JDK 发行版：

| ID | 发行版 |
| --- | --- |
| `temurin` | Eclipse Temurin |
| `microsoft` | Microsoft Build of OpenJDK |
| `corretto` | Amazon Corretto |
| `zulu` | Azul Zulu Community |
| `liberica` | BellSoft Liberica JDK 标准版 |
| `openjdk` | Oracle 发布的 GPL OpenJDK，不是 Oracle JDK |
| `graalvm-community` | GraalVM Community Edition |

## 安装如何保证安全

wsdk 不会把未完成的下载直接暴露为可用 SDK。一次安装会依次执行：

```text
解析版本 → 检查磁盘 → 流式下载 → 校验摘要 → 安全解压
        → 验证目录结构 → 原子提交安装目录与状态
```

- Java 包使用 Feed 提供的 SHA-256；Maven 包使用 Maven Central 的 SHA-512。
- ZIP 中的绝对路径、盘符、UNC、`..` 穿越、符号链接和损坏条目会被拒绝。
- 安装在唯一暂存目录中完成，验证成功后才提交到最终位置。
- 同一用户的变更操作由进程锁串行化。
- 元数据在线获取失败时，可回退到仍然有效且包含所需包的本地缓存。
- 再次安装相同 selector 只报告已安装，不会静默升级或覆盖。

## Java 安装 Hook

Java 新安装支持两个可选的本机 Windows PowerShell 5.1 脚本：

```text
%USERPROFILE%\.wsdk\hooks\java\pre-install.ps1
%USERPROFILE%\.wsdk\hooks\java\post-install.ps1
```

`pre-install.ps1` 在下载前执行，`post-install.ps1` 在安装和状态提交后执行。每个 Hook 最多运行 5 分钟；失败或超时会输出 warning，但不会把已经验证成功的 SDK 安装标记为失败。

Hook 以 `-NoProfile -NonInteractive -ExecutionPolicy Bypass` 运行，并接收：

```text
WSDK_ROOT
WSDK_SDK
WSDK_SELECTOR
WSDK_RESOLVED_VERSION
WSDK_INSTALL_HOME
WSDK_HOOK_PHASE
```

重复安装已有 selector 不会再次运行 Hook。Hook 仅适用于 Java。

## 安装器行为

Windows 安装器会：

- 将程序安装到 `%USERPROFILE%\.wsdk`，全程无需提权。
- 安装 PowerShell 包装模块，并幂等配置 Windows PowerShell 5.1 与 PowerShell 7+ profile。
- 在用户级 `PATH` 中加入 wsdk、Java `current\bin` 和 Maven `current\bin`。
- 设置用户级 `JAVA_HOME` 与 `MAVEN_HOME`。
- 保留已有 profile 内容，不修改 PowerShell Execution Policy。

卸载器只移除 wsdk 自己写入的 profile 标记块和环境变量条目。JDK、Maven、缓存和状态默认保留，只有确认后才会删除。

## 当前边界

- 仅支持 Windows 10/11 x64、Windows PowerShell 5.1 和 PowerShell 7+。
- 不支持 CMD、Git Bash、WSL、Windows ARM64 或 Windows 7/8.1。
- Java 不支持精确补丁/构建选择、同一 selector 的多个补丁版本、自动更新或自更新。
- 不支持项目级配置、目录自动切换、离线归档导入或外部 JDK 注册。
- 不提供 Oracle JDK、Oracle GraalVM、JBR/JCEF、JRE、EA 或 preview 构建。
- 不修改 IntelliJ IDEA 项目 SDK，也不重启任何运行中的应用。

默认 JDK 或 Maven 不能直接卸载。请先切换默认版本，再卸载原版本：

```powershell
wsdk default java microsoft-17
wsdk uninstall java temurin-21
```

## 本地开发

需要 Rust 1.85+、`x86_64-pc-windows-msvc` target、Visual Studio Build Tools 与 Windows SDK。

```powershell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
powershell -NoProfile -ExecutionPolicy Bypass -File tests\powershell\Run-Tests.ps1
```

构建 release 二进制与 Inno Setup 安装程序：

```powershell
.\build.ps1

# 同时运行 Rust 与 PowerShell 测试
.\build.ps1 -RunTests
```

使用非默认 Inno Setup 路径时：

```powershell
.\build.ps1 -IsccPath 'D:\Tools\Inno Setup 6\ISCC.exe'
```

产物位于 `installer\output\wsdk-setup-<version>-x64.exe`。发布前请确保 `Cargo.toml` 与 `installer\wsdk.iss` 中的版本一致。

真实 Feed 兼容测试默认被忽略，需显式运行：

```powershell
cargo test --test live_feed -- --ignored
```

## License

[MIT](./Cargo.toml)
