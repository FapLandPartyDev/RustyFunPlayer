# 更新内容

## v0.1.0

- **Linux 桌面播放器** — 将多轴 funscript 与视频和游戏同步，为每个轴单独调整运动，并使用快捷键控制播放。
- **设备连接** — 通过串口 TCode、网络输出、Intiface/Buttplug 或 The Handy 控制设备。其他应用可通过虚拟 TCode 串口、基于 UDP、TCP 或 WebSocket 的 TCode，或 Intiface 中继发送运动数据。**全部停止**会暂停播放，并向所有可连接的设备发送停止命令。
- **媒体与游戏集成** — 连接媒体播放器、VR 播放器和媒体服务器，启动 EDI 游戏，并通过 Funlink 接受兼容应用的连接邀请；Funlink 还会提供正在运行的 VLC、MPC-HC、MPC-BE 和 Intiface Central。
- **Linux 安装与配置** — 通过 NixOS 或 Home Manager 配置应用，也可使用支持自更新的 AppImage。界面支持英语和简体中文。
