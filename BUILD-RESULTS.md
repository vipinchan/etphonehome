# BlueTether 0.1｜2026-12-17 构建记录

## 阶段判定

**可以进入获准设备的兼容性试验，不能作为生产版本。** 当前只有 Debian 13 x86_64 构建环境。未连接要求的 M1 / Tahoe 26.5 和红米 / Android 16；没有使用 Mac 模拟器代替真机，也没有远程修改设备、安装证书或运行特权网络操作。

|交付文件|SHA-256|
|---|---|
|BlueTether-Android-0.1.apk|`d4c15b049de39de846406d6c0c341a1b0d60bd30038f11e8517be7b8bc77db6f`|
|BlueTether-Mac-arm64-0.1.pkg|`b88f4359f38fb68d8fb45c17aac2873c3116107762c3e669ba4035107afff3cf`|

在两个安装文件所在目录执行 `shasum -a 256 BlueTether-Android-0.1.apk BlueTether-Mac-arm64-0.1.pkg` 比对。原始哈希表在 [SHA256SUMS](bluetether/evidence/SHA256SUMS)。APK 为独立测试签名，证书 SHA-256：`542b8de7422ad079b0715978e926419b83c1e9ea747cf0fc75c2bcec293c1723`。不提供签名私钥。用自己的签名重新构建会改变文件哈希。

## 本轮实际运行

|范围|结果及证据|不涵盖|
|---|---|---|
|Rust 安全与协议测试|[7 项通过](bluetether/evidence/rust-safety.txt)：13 条协议向量、篡改/重放、双向过滤、路由归属及同意条件|未调用 Mac 系统路由或蓝牙|
|Kotlin 与 APK|[13 条向量、逐字节拆帧/连帧、坏帧、4 种口令、网络选择条件均通过](bluetether/evidence/android.txt)；D8、zipalign、apksigner v3 验签通过；入口及三项权限与清单相符|未执行 Activity、系统授权或真机监听|
|跨语言联调|[Rust 对真实 Kotlin TetherSession](bluetether/evidence/interop-loopback.txt)，仅以 127.0.0.1 TCP 代替蓝牙链路；错误口令拒绝、正确认证、4 次不同挑战 IP 往返、主动断开通过|不是 RFCOMM，也不是外网测试。测试端固定口令和监听器不进入 APK|
|上游 JVM 测试|[42 项通过](bluetether/evidence/jvm-relay.txt)，UserspaceRelayTest、SessionLoopTest、ServerHandshakeTest；覆盖本地 TCP/UDP、异常及重连循环|未走手机 Network.bindSocket 或 Mac utun|
|Mac 包|[arm64 可执行文件与 PKG 结构检查](bluetether/evidence/mac-offline.txt)：校验主程序 213 页、辅助程序 174 页的 SHA-256、Info.plist、资源、嵌套代码目录；解包与组装目录比对一致；仅引用系统库|非苹果签名信任校验。没有运行 Xcode、苹果 codesign、Installer、Gatekeeper、TCC、SDP、RFCOMM、utun 或断线撤回|
|真机脚本|bash 语法检查通过；在 Linux 正确拒绝设备模式|未执行真实网络快照或蓝牙测试|

证据保留测试结果，已替换构建机路径并省去跨语言测试中的中间日志。早期包的第三方工具 rcodesign verify 对 ad-hoc 空 CMS 报错，未据此声明苹果验签成功；最终包采用离线结构和页摘要核查，不等于苹果认可。**PKG 未做 Developer ID 签名或公证**，应用是 ad-hoc 形式，可能被系统拒绝或无法启动。须在受信任 Apple 构建环境重建并验证，才适合扩大分发。

## 源码边界与复现

上游 [v0.9.8，d097cf2](https://github.com/CanuteTheGreat/etphonehome/tree/d097cf27022638d81919e221816180223fc2fac8)；五份规格先于实现落库（本地规格提交 `f3333e9d364878315a13237e8b7982a91ca90bc8`）。压缩包包含独立入口及构建所需的上游源码、协议样例和许可，不包含上游完整 Git 历史、官方客户端签名文件、下载的依赖和编译缓存。BlueTether 变更集中在 `bluetether/`，没有重构上游核心。`desktop/`、`android/` 是复用或审计对象，**不要运行上游的产品安装脚本**。

### 准备并做主机软件测试

所有命令从解压根目录运行。使用 JDK 21、Python 3、zip、Rust/Cargo（本次 1.100.1）。首次准备从 Maven Central 和 crates.io 下载依赖，脚本校验固定 JAR 的 SHA-256，Rust 项目含锁文件。请给 KT_LIB 使用干净的专用目录，避免混入其他版本的 JAR。

```bash
export KT_LIB="$PWD/bluetether/out/kotlin-deps"
python3 bluetether/build/fetch-kotlin.py
bash bluetether/build/kotlin.sh
(cd bluetether/mac && cargo test --locked --test safety)
bash bluetether/tests/interop.sh
bash bluetether/tests/relay.sh
```

### Android

实际使用 SDK Platform 36、Build Tools 36.0.0、Kotlin 2.2.21、coroutines 1.10.2，Java 17 字节码。Android Studio SDK 或 sdkmanager 安装上述平台和工具，设置 ANDROID_HOME。通过自有安全渠道准备测试 PKCS12，别名 `bluetether`，私钥与证书库口令相同，放在源码目录之外。没有私钥时可自行用 JDK 的 keytool 交互生成独立测试证书；不要将口令写入源码、命令行或构建日志。

```bash
# 在 bash 中运行，先准备 KT_LIB，确认 ANDROID_HOME 指向已获准的 SDK。
export BT_KEYSTORE="$HOME/BlueTether-local-test.p12"
# 仅在尚无此测试密钥时执行下一行，按提示设置口令
test -e "$BT_KEYSTORE" || keytool -genkeypair -alias bluetether -keyalg RSA -keysize 3072 -storetype PKCS12 -keystore "$BT_KEYSTORE" -validity 365 -dname "CN=BlueTether Local Test"
read -r -s -p '测试证书库口令：' BT_STOREPASS; echo
export BT_STOREPASS
bash bluetether/build/android.sh
unset BT_STOREPASS
```

### Apple Silicon：首选原生重建（本轮未执行）

在获准使用的 Mac 安装 Xcode 命令行工具、Python 3 和 Rust arm64 工具链，不载入交叉编译的 env。无需管理员权限即可构建。默认产物也是 ad-hoc 应用，未对安装器签名；正式分发需单独完成身份签名、公证和安装回归。

```bash
rustup target add aarch64-apple-darwin
bash bluetether/build/mac.sh
```

安装文件默认输出到 `bluetether/out/`。本次 Linux 交叉构建使用 Rust 1.100.1 aarch64-apple-darwin、Zig 0.14.1、rust-lld、apple-codesign 0.29.0、macospkg 0.7.3。`bluetether/build/linux-cross/` 保留实际的编译及链接包装脚本样本和布局说明（env 中 BT 是工具目录）。运行 `mkstubs.py` 仅生成公开框架的链接符号声明；`native/PublicABI.h` 仅提供交叉编译阶段的公开接口声明。**没有打包模拟框架或 Apple SDK**；运行时需要 Mac 自带的 IOBluetooth、AppKit 等系统库。交叉编译不能验证真实 SDK 的完整声明、系统权限和动态行为；原生构建改用 Apple 头文件。

## 当前实现的限制

- 只做蓝牙前台检测、经授权的临时点对点网络及单个公网目标的 TCP / UDP；不接管默认路由、IPv6、DNS、代理和 VPN。未集成托盘、常驻服务、完整网络共享、自动更新和正式签名。设置 `--host` 前，需在手机端明确允许联网。手机用系统已有的 Network，固定选择失效即停止。无法识别所有管理策略。
- 单目标和点对点模式要求物理默认路径、无明显 VPN 或路由冲突。Mac 短时辅助进程不常驻，与用户态会话之间使用本地数据报；掉线后通过停止信号和心跳超时退出。卸载路由前仅匹配该目标及本次接口，不覆盖其他路径。此为**代码设计**，不代表真机清理已验证。
- 设备准入：先做 [D01 至 D04](TC.md)，再做 D05 至 D12；若安装即被拦截先处理获准的签名和分发，若 SDP 失败先核对配对、权限及监听，不在此前投入大规模 UI 或系统改造。
