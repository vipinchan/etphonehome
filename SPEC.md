# BlueTether｜技术设计与仓库审计

**基线** [ET Phone Home v0.9.8](https://github.com/CanuteTheGreat/etphonehome/tree/d097cf27022638d81919e221816180223fc2fac8) · MIT · 完整保留根目录 LICENSE 和版权声明。独立命名、独立签名、独立包标识。仅给测试者提供原型，非官方更新。

## 1. 已核实的分界

|源文件或目录|实际行为|本次处理|
|---|---|---|
|android/app/src/main/java/com/etphonehome/service/TetherService.kt，serveBluetooth|安全 RFCOMM 监听、TokenManager、SessionLoop、TetherSession、ProGate|复用监听方式；独立 Android 前台测试入口，不改官方授权与计费，不加载其 UI、USB、root、商店模块|
|android/core/src/main/kotlin/com/etphonehome/|MessageStream 保证完整读、串行写；ServerHandshake 做版本和口令校验；TetherSession 管理心跳、统计、UserspaceRelay|直接使用协议、会话、过滤与用户态中继源码；不提供 rootStart|
|UpstreamNetworks.kt、relay/UpstreamPolicy.kt|自动防止路由回环；蓝牙无 downlink 地址，通常走系统默认；不是手动出口选择器|在 RelayConfig.socketPreparer 注入显式选择；TCP/UDP 同策略，外部 ICMP 不另选出口|
|desktop/common/src/runner.rs|Linux 通过 BlueZ 的 client profile 按 UUID 做 SDP，保活 ProfileHandle 后调用 session::handshake_stream；非 Linux 路径报不支持|改造点在流接入，不把 BlueZ 移植到 Mac，不硬编码频道|
|desktop/common/src/protocol.rs、session.rs、bsdtun.rs|协议与传输解耦；macOS 用 PF_SYSTEM utun、4 字节地址族头、ifconfig|复用握手、封帧、会话转发和 utun。Bluetooth 不调用 TCP/TLS 路径|
|desktop/common/src/runner.rs、cli.rs|上游默认管理路由；macOS 用两条 /1 和 scutil；--no-routes 跳过路由及 DNS，但仍建网卡|默认只测链路；另设临时点对点及单目的选项，不接管默认网络|
|desktop/tray、desktop/packaging/macos|菜单及 launchd 服务、安装脚本|这些假设与最小 POC 权限不同。真机通过前不安装常驻服务、不重构菜单|

上游构建：android/gradlew 对应 Gradle 9.8.2，AGP 9.5.0、Kotlin 2.4.21、compileSdk 37、targetSdk 36，core 是 JDK 25 工具链 / JVM 17 字节码的 composite build；原版 release 需签名。desktop 是 Rust 2021 Cargo workspace，macos 调 common，默认使用 usb-libusb，Linux 的 bluer 和 D-Bus 有平台条件。原版安装脚本依赖 Mac 的构建、打包环境。原型使用独立的小型构建入口，具体版本以复现说明和构建记录为准。

## 2. 选择与接口

1. 直接用官方 Android 版：最省改动，但需已授权 Pro，且蓝牙没有所需的手动出口。保留官方原样，不将其商业授权作为独立测试版的前提。
2. **选择：独立测试入口 + MIT 共用内核。** 设备端沿用安全 RFCOMM 监听方式，并复用现有 Kotlin Session、Rust 协议和 utun。避免带入与本需求无关的 USB / 商店 / 常驻高权限服务。调用链稳定后再决定是否向上游提平台适配。
3. 放弃 BLE GATT 与系统 PAN：前者会重写两端数据面，后者违反环境要求。

```
Mac 前台：已配对设备 → IOBluetooth SDP → 动态 RFCOMM → Unix socketpair → Rust
                                                              │
           默认：内存 ICMP 回环探测 ← 认证、分帧、会话 → 可选：受限 utun 进程
                                                              │
Android：已配对设备白名单 → 安全 RFCOMM → ServerHandshake → TetherSession
                                             └→ UserspaceRelay → TCP / UDP → 用户选定的允许出口
```

- 蓝牙服务取上游 UUID 6b1c0f53-4e3a-4d7e-9c5b-455450484f4e，勿同时开启两个同 UUID 的服务。IOBluetoothDevice.pairedDevices 只选精确地址或唯一名称；异步 performSDPQuery，查 getServiceRecordForUUID 和 getRFCOMMChannelID，再 openRFCOMMChannelAsync。IOBluetooth 运行在用户会话的主 RunLoop，按协商 MTU 分片；队列有界，并发关闭不丢失 FD 所有权。
- 原生 ↔ Rust FFI 的边界只传局部字节流 FD、设备选择和结果状态，禁止把令牌放到命令行、日志、磁盘或广播里。RFCOMM 回调不是帧边界。数据传输基于已配对链路加密，不宣称额外 TLS 或端到端加密。
- ETPH v1.0：大端头 45 54 / 类型 1 字节 / 长度 2 字节，最大负载 65535；0x01 请求含蓝牙能力位 4 和口令，0x02 响应校验主版本及蓝牙能力；0x03 IP、0x04 统计、0x06 断开、0x07 心跳、0x08 错误。速率与延迟必须实测。官方返回 ProRequired 应停止，不得降级或伪装。
- 手机动态生成仅本次服务有效的高熵口令，连接仅限选定已配对设备。拒绝空令牌与错误令牌。Android 运行时授权 BLUETOOTH_CONNECT，另需 INTERNET、ACCESS_NETWORK_STATE；不扫描位置，不申请 Root。按注册监听的网络能力过滤；指名出口时只绑定已验证且政策准许的 Network；失效时拒绝，禁用静默切换，不使用进程级改绑。
- Mac 应用给出 NSBluetoothAlwaysUsageDescription。默认不运行 sudo。临时 utun 只经用户显式授权，点对点地址限定在 192.0.2.1 和 192.0.2.2，若该测试段已被占用请停止。单目的测试不可接管默认路线，拒绝保留网段、覆盖精确路由和可疑隧道；退出释放 utun 及本次新增项，不回写旧全局配置。DNS 只读，测试 UDP 用指定服务器 IP，不新增解析器。服从管理策略，不承诺程序能识别所有企业规则。
- 进程状态：未连接 → 查询服务 → 打开通道 → 认证 → 探测或联网 → 主动停止/断开 → 清理 → 可选限次重试。权限拒绝、认证失败、设备名冲突、路由冲突不无限重试。重连重新查 SDP，旧会话不复用。日志输出阶段、状态、计数，避免凭据、载荷和完整设备地址。
- 打包：测试 APK 和 Apple Silicon 内测产物分别注明签名、公证、静态验证和真机状态。默认不发布、不上传外部 CI、不安装守护进程。正式版须 Mac 原生重编、测试、Developer ID 签名、公证、校验和升级验证。

## 3. 一手依据

[Apple IOBluetoothDevice](https://developer.apple.com/documentation/iobluetooth/iobluetoothdevice) · [异步打开](https://developer.apple.com/documentation/iobluetooth/iobluetoothdevice/openrfcommchannelasync(_:withchannelid:delegate:)) · [MTU 与写完成](https://developer.apple.com/documentation/iobluetooth/iobluetoothrfcommchannel/writeasync(_:length:refcon:)) · [蓝牙用途声明](https://developer.apple.com/documentation/bundleresources/information-property-list/nsbluetoothalwaysusagedescription) · [Android 蓝牙权限](https://developer.android.com/develop/connectivity/bluetooth/bt-permissions) · [RFCOMM](https://developer.android.com/develop/connectivity/bluetooth/connect-bluetooth-devices) · [Network.bindSocket](https://developer.android.com/reference/android/net/Network) · [Android 网络状态](https://developer.android.com/develop/connectivity/network-ops/reading-network-state) · [源仓库](https://github.com/CanuteTheGreat/etphonehome/tree/v0.9.8)。
