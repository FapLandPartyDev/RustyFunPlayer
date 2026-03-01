# 更新内容

## v0.1.0

- **Linux 桌面播放器** — 将多轴 funscript 与视频和游戏同步，为每个轴单独调整运动，并使用快捷键控制播放。
- **设备连接** — 通过串口 TCode、网络输出、Intiface/Buttplug 或 The Handy 控制设备。其他应用可通过虚拟 TCode 串口、基于 UDP、TCP 或 WebSocket 的 TCode，或 Intiface 中继发送运动数据。**全部停止**会暂停播放，并向所有可连接的设备发送停止命令。
- **媒体与游戏集成** — 连接媒体播放器、VR 播放器和媒体服务器，启动 EDI 游戏，并通过 Funlink 接受兼容应用的连接邀请；Funlink 还会提供正在运行的 VLC、MPC-HC、MPC-BE 和 Intiface Central。
- **Linux 安装与配置** — 通过 NixOS 或 Home Manager 配置应用，也可使用支持自更新的 AppImage。界面支持英语和简体中文。
- **局域网上的 Funlink** — 打开 **在局域网中查找应用和设备** 后，可通过 DNS-SD 和 Funlink 信标发现其他计算机或 Wi-Fi 开发板上的 TCode 设备、OFS 和 Intiface，并收到连接邀请。可添加其他子网上的地址、重新搜索，并按设备和地址记住你的选择。在 NixOS 上，`programs.rustyfunplayer.funlinkLan.openFirewall` 会打开所需端口。
- **TCode 网络邀请** — 通过 UDP、TCP 或 WebSocket 通告 TCode 的设备会显示一键 **连接** 卡片。
- **诊断** — 显示 Funlink 是否在局域网上监听、发现了多少应用和设备，以及无法监听时该如何处理。
- **TCode v0.4 示例设备**，SR6 模拟器也可通过 `--funlink` 通告自己。
- **安全须知** — “信息”对话框和文档首页说明了如何设置安全限制、如何随时停止，以及使用本应用的风险由你自行承担。
