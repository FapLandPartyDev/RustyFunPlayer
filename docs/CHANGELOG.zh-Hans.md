# 更新内容

## v0.1.4

### 修复

- **PlayHound** — 使用普通或扩展 OFS 时，实时动作（包括 Intense 模式）不再在每次更新时重新同步。

## v0.1.3

### 修复

- **设置** — 在“经典”和“混合器”界面中，调整窗口大小时，标题栏会保持紧凑，为设置项留出更多空间。

## v0.1.2

### 新功能

- **按来源保存无脚本时的运动** — 开启“按集成保存设备范围”后，每个来源和 EDI 游戏还会记住各轴在没有脚本时的行为（如“无运动”或“随机”），并在连接时恢复。
- **IVE 脚本来源** — IVE 连接时，其来源会显示已加载脚本的出处，例如“脚本来自 discuss.eroscripts.com”。

### 修复

- **FapTap 脚本** — 网页来源中的 FapTap 视频可再次加载脚本。FapTap 现在只向访问过其观看页面的用户提供脚本。

## v0.1.1

### 新功能

- **macOS（实验性，未经测试）** — 提供适用于 Apple 芯片和 Intel Mac 的磁盘映像，可将本仓库作为 tap 通过 Homebrew 安装。应用带有菜单栏图标，快捷键和局域网功能使用 macOS 权限，并可驱动 USB 串口设备。它仅在 macOS 虚拟机中检查过，从未在真实 Mac 上使用，因此可能存在错误。请参阅 [macOS 指南](https://github.com/FapLandPartyDev/RustyFunPlayer/blob/main/docs/MACOS.md)。
- **选择界面布局** — 首次启动时会询问你想使用“经典”还是“混合器”界面，并分别显示预览。之后可随时在设置中切换。NixOS 和 Home Manager 软件包仍默认以经典界面启动。

## v0.1.0

RustyFunPlayer 首个公开版本：一款原生 Linux 桌面应用，可将多轴 funscript 与视频和游戏同步。它是 MultiFunPlayer 的独立重写版本，使用 Rust 和 GPUI 构建。

### 支持的功能

- **播放** — 多轴 funscript，支持按轴调整、运动生成器、设备范围、智能限制和快捷键，包括 Wayland 全局快捷键。
- **来源** — mpv、VLC、MPC-HC、MPC-BE、OpenFunscripter、DeoVR、HereSphere、Whirligig、Plex、Jellyfin、Emby、在独立 Chromium 窗口中播放的网页视频、FapLand、EDI 游戏（也支持 Wine 和 Proton）以及 IVE。
- **脚本** — 本地脚本库和在线脚本库，包括 FapTap。
- **输出** — 串口 TCode、基于 UDP、TCP 和 WebSocket 的 TCode、Intiface/Buttplug、The Handy（HSSP、HSP 和 HDSP）以及录制到文件。
- **供其他应用使用的输入** — 虚拟 TCode 串口（也可作为 USB 设备）、基于 UDP、TCP 和 WebSocket 的 TCode，以及 Intiface 中继。
- **Funlink** — 正在运行的应用（包括 VLC、MPC-HC、MPC-BE 和 Intiface Central）会显示一键连接邀请；开启后，局域网上的应用和 Wi-Fi TCode 设备也会显示。
- **全部停止与恢复** — 暂停播放，并向所有可连接的设备发送停止命令，可在窗口、托盘或快捷键中使用。
- **界面** — 带实时限制推子和 3D 设备视图的混音器界面、托盘图标、桌面通知、用于排查设置问题的诊断、MCP 控制，以及英语和简体中文界面。
- **安装** — 支持声明式设置的 NixOS 和 Home Manager 模块，以及可自更新的 x86_64 AppImage。

### 已测试

- 通过串口 TCode 播放 OSR 设备，配合 FapLand、EDI 游戏、IVE 和网页视频。这些流程的实际使用最多。
- 以 OpenFunscripter 3.2.0 和 mpv 作为来源，包括在已启动的 NixOS 系统中安装后测试。
- FunSync Player 0.11.0 通过虚拟串口、USB 串口设备和 Intiface 中继连接。
- Intiface Engine 5.0.4 配合模拟设备。
- AppImage 已在 Ubuntu 24.04、Linux Mint 22、Debian 13、Fedora 41 和 43、openSUSE Tumbleweed 以及 Arch Linux 上测试。

其他功能均有自动化测试覆盖，但实际使用较少，仍可能存在错误。播放前请先设置设备的行程限制，并确保随时可以使用 **全部停止**；使用本应用的风险由你自行承担。
