# wsdk

`wsdk` 是面向 Windows 10/11 x64 的原生 Java SDK 版本管理器。它允许同一用户安装多个 JDK 发行版、在当前 PowerShell 会话中临时切换 JDK，并通过稳定的 `current` Directory Junction 设置默认 JDK。

V1 只支持 Windows PowerShell 5.1 和 PowerShell 7+，只支持 Java，不需要预装 JDK/JRE，也不需要管理员权限。

## 安装

从发布页下载 `wsdk-setup-<version>-x64.exe` 并运行。安装器将：

- 把 `wsdk.exe` 安装到 `%USERPROFILE%\.wsdk\bin`。
- 安装安全的 PowerShell 包装模块。
- 幂等配置 Windows PowerShell 5.1 和 PowerShell 7 profile，不覆盖已有内容。
- 在用户级 `PATH` 中各添加一次 wsdk 和 Java `current\bin`。
- 将用户级 `JAVA_HOME` 设置为 `%USERPROFILE%\.wsdk\candidates\java\current`。
- 不修改 PowerShell Execution Policy；若策略可能阻止 profile 加载，会显示警告。

安装后请重新打开 PowerShell。

## 命令

```powershell
wsdk list java
wsdk install java temurin-21
wsdk list maven
wsdk install maven 3.9
wsdk use java microsoft-17
wsdk default java temurin-21
wsdk current java
wsdk uninstall java microsoft-17
wsdk version
wsdk help
wsdk install --help
```

## Install hooks

Java 新安装可以执行两个可选的本机 Windows PowerShell 5.1 脚本：

```text
%USERPROFILE%\.wsdk\hooks\java\pre-install.ps1
%USERPROFILE%\.wsdk\hooks\java\post-install.ps1
```

`pre-install.ps1` 在下载前执行，`post-install.ps1` 在 JDK 安装并写入状态后执行。已经安装的 selector 再次执行 `install` 时不会运行 Hook。每个脚本最多运行 5 分钟；启动失败、非零退出或超时只向 stderr 输出 warning，不影响安装结果或 wsdk 的成功退出码。多步骤由入口脚本自行顺序执行或调用同目录下的辅助脚本。

脚本以 `-NoProfile -NonInteractive -ExecutionPolicy Bypass` 运行，工作目录为 `%USERPROFILE%\.wsdk\hooks\java`，并接收以下进程级环境变量：

```text
WSDK_ROOT
WSDK_SDK
WSDK_SELECTOR
WSDK_RESOLVED_VERSION
WSDK_INSTALL_HOME
WSDK_HOOK_PHASE
```

pre 阶段的 `WSDK_INSTALL_HOME` 是尚未创建的目标路径，post 阶段该目录已经存在。wsdk 不会为 Hook 改写 `JAVA_HOME`。

selector 的唯一格式是 `<distribution-id>-<java-major>`。例如 `temurin-8`、`temurin-21` 和 `graalvm-community-21`。

`wsdk list java` 输出 `Selector`、`Version`、`Status` 三列，例如：

```text
Selector              Version    Status
graalvm-community-21  21.0.8+9   available
microsoft-17          17.0.12+7  installed
temurin-21            21.0.8+9   installed, default
```

第一列的 Selector 是可直接执行的参数，可以原样复制到 `install`、`use`、`default` 和 `uninstall` 命令中。

支持的发行版 ID：

| ID | 发行版 |
| --- | --- |
| `temurin` | Eclipse Temurin |
| `microsoft` | Microsoft Build of OpenJDK |
| `corretto` | Amazon Corretto |
| `zulu` | Azul Zulu Community |
| `liberica` | BellSoft Liberica JDK 标准版 |
| `openjdk` | Oracle 发布的 GPL OpenJDK，不是 Oracle JDK |
| `graalvm-community` | GraalVM Community Edition |

## 版本与安装语义

selector 是远程浮动别名，但在本地只有一个安装槽。第一次安装时，wsdk 从 JetBrains JDK Feed 解析最新稳定 GA 补丁版本并把完整版本记录到本地状态。再次安装同一 selector 只报告已经安装，不会静默升级或替换文件。

在线元数据通过 HTTPS 获取，只有通过白名单映射和完整校验的响应才会原子替换缓存。网络不可用时，`list` 和 `install` 可以使用仍可解析且包含所需包的缓存；`list` 会明确标记缓存来源。

安装过程会检查可用空间、流式下载、验证 Feed 提供的 SHA-256、安全解压到唯一暂存目录、验证 `bin\java.exe` 和 `bin\javac.exe`，然后才原子提交最终目录和状态。ZIP 绝对路径、盘符、UNC、`..` 穿越、符号链接和损坏归档都会被拒绝。

在交互式终端中，安装进度写入 stderr：先显示 resolving，下载时显示百分比、已下载字节、总字节、速度和 ETA，随后显示 verifying 与 extracting。进度总量来自下载响应的 `Content-Length`；feed 中的归档大小只用于磁盘空间预检和下载后的完整性检查。服务器未提供 `Content-Length` 时，下载阶段改用 spinner，并只显示已下载字节和速度，不虚构百分比、总字节或 ETA。stderr 被重定向或不是终端时，只输出稳定的阶段行，不包含动态进度条或控制字符。安装的最终结果始终写入 stdout，因此脚本可以分别处理结果和诊断进度。

## 临时选择与默认选择

`wsdk use java <selector>` 只修改调用它的 PowerShell 进程：

```text
JAVA_HOME=<selector 的具体安装目录>
PATH=<具体安装目录>\bin;<移除旧 wsdk Java 条目后的 PATH>
```

它不会修改用户环境变量、`current` Junction 或其他终端。重复调用不会积累旧 wsdk Java PATH 项，也不会删除用户自行配置的外部 Java 路径。

`use` 只接受已经安装且健康的 Selector；它不会自动下载或安装 JDK。请先执行 `wsdk install java <selector>`。

`wsdk default java <selector>` 将 `current` Junction 安全切换到已安装且健康的 selector，并将当前 PowerShell 返回到稳定的 `current` 路径。安装第一个 JDK 时会自动设为默认；安装后续 JDK 不改变默认。

已经运行的程序保留它启动时的环境变量字符串。wsdk 不会替换 IntelliJ IDEA 已运行的 JVM，不会重启 IDEA、Maven、Gradle 或守护进程，也不会修改 `.idea` 或 Project SDK。默认切换后，已有应用可能需要重启；若它保存的是稳定 `current` 路径，未来子进程可能解析到新目标。

## 卸载

默认 JDK 不能卸载。先将其他已安装 JDK 设为默认，再卸载原默认版本：

```powershell
wsdk default java microsoft-17
wsdk uninstall java temurin-21
```

Windows 卸载器只移除 wsdk 拥有的 profile 标记块和用户 PATH 项；只有当 `JAVA_HOME` 仍等于 wsdk 管理的 `current` 路径时才移除它。卸载器会询问是否同时删除 JDK、归档、缓存和状态，默认选择“否”，防止意外删除大量 SDK 数据。

## V1 不包含

- Maven 或其他 SDK。
- CMD、Git Bash、WSL、Windows ARM64、Windows 7/8.1。
- 精确补丁/构建选择、同一 selector 的多个补丁版本、升级/更新、自更新。
- 项目级配置、目录自动切换、离线归档导入、外部 JDK 注册。
- Oracle JDK、Oracle GraalVM、JBR/JCEF、Liberica Full、JRE、EA/preview/Loom/Valhalla。
- 自动修改 IntelliJ IDEA 项目配置或重启任何运行中的应用。

## 开发验证

```powershell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
powershell -NoProfile -ExecutionPolicy Bypass -File tests\powershell\Run-Tests.ps1
cargo build --release --target x86_64-pc-windows-msvc
```

## 构建 Windows 安装程序

可以在仓库根目录使用构建脚本一次性重新生成 release 二进制和安装程序：

```powershell
.\build.ps1
```

如果当前 PowerShell 执行策略禁止直接运行本地脚本，可以仅为本次构建进程绕过：

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\build.ps1
```

如需在构建前运行 Rust 与 PowerShell 测试：

```powershell
.\build.ps1 -RunTests
```

脚本会自动查找 Inno Setup 6/7。使用非默认安装位置时，可以显式指定编译器：

```powershell
.\build.ps1 -IsccPath 'D:\Tools\Inno Setup 6\ISCC.exe'
```

构建环境需要：

- Windows 10/11 x64。
- Rust 1.85 或更高版本，以及 `x86_64-pc-windows-msvc` target。
- Visual Studio Build Tools（包含 MSVC 和 Windows SDK）。
- [Inno Setup](https://jrsoftware.org/isdl.php) 6 或 7。

发布新版本前，先确保 `Cargo.toml` 中的 `package.version` 与
`installer\wsdk.iss` 中的 `MyAppVersion` 完全一致。

在仓库根目录执行：

```powershell
rustup target add x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc

# Inno Setup 7（当前用户安装时请按实际安装目录调整）
& "C:\Program Files\Inno Setup 7\ISCC.exe" installer\wsdk.iss
```

如果使用 Inno Setup 6 的默认安装目录，最后一条命令改为：

```powershell
& "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" installer\wsdk.iss
```

编译成功后会生成：

```text
installer\output\wsdk-setup-<version>-x64.exe
```

安装脚本会打包以下文件，因此运行 `ISCC.exe` 前必须先完成 release 构建：

- `target\x86_64-pc-windows-msvc\release\wsdk.exe`
- `shell\Wsdk.PowerShell.psm1`
- `installer\Wsdk.Integration.ps1`

可以用以下命令核对产物版本和 SHA-256：

```powershell
$setup = Get-Item installer\output\wsdk-setup-*-x64.exe
$setup.VersionInfo | Select-Object ProductName, ProductVersion
Get-FileHash $setup.FullName -Algorithm SHA256
```

常规测试只使用录制 Feed 夹具和本地临时文件，不访问公网、不运行下载的 JDK。真实 Feed 兼容测试需要显式执行：

```powershell
cargo test --test live_feed -- --ignored
```
