## 设置窗口：页面、常规页和 Funlink 页。

settings-page-general = 常规
settings-page-interface = 界面
settings-page-device = 设备
settings-page-theme = 主题
settings-page-input = 输入
settings-page-shortcut = 快捷键
settings-page-funlink = Funlink
settings-page-doctor = 诊断
settings-page-whats-new = 更新内容

settings-managed-notice = 设置由 Nix 管理。更改仅在本次会话中有效。
settings-close = 关闭设置

settings-row-label = { $label }：

## 常规页

settings-section-window = 窗口
settings-section-diagnostics = 诊断
settings-section-updates = 更新
settings-section-connections = 连接

settings-integration-range = 按集成保存设备范围
settings-integration-range-description = 为每个集成分别保存设备范围以及各轴在没有脚本时的运动，并在连接时自动恢复
settings-always-on-top = 窗口置顶
settings-always-on-top-description = 让主窗口保持在其他窗口之上
settings-stacking-compositor = 窗口层叠由合成器控制
settings-stacking-desktop = 窗口层叠由桌面控制
settings-always-on-top-error = 无法更改窗口置顶：{ $error }
settings-background-fps = 限制后台帧率
settings-background-fps-description = 将未获得焦点的主窗口限制为 30 FPS 以节省电量。更改立即生效。
settings-allow-resize = 允许调整窗口大小
settings-resize-compositor = 手动调整窗口大小由合成器控制
settings-remember-location = 记住窗口位置
settings-remember-location-description = 启动时恢复上次的窗口位置
settings-location-compositor = 窗口位置由合成器控制
settings-compositor-controlled = { $label }（由合成器控制）
settings-compositor-badge = 合成器

settings-orientation = 应用方向
settings-orientation-modern = 应用方向

settings-show-errors = 错误显示方式

settings-log-level = 日志级别
settings-log-trace = 跟踪
settings-log-debug = 调试
settings-log-info = 信息
settings-log-warn = 警告
settings-log-error = 错误
settings-log-fatal = 致命
settings-ui-logging = 启用界面日志
settings-json-logging = 启用 JSON 日志

settings-check-updates = 启动时检查更新
settings-update-channel = 更新渠道
settings-update-stable = 稳定版
settings-update-prerelease = 预发布版

settings-enable-mcp = 启用 MCP
settings-mcp-error = 无法启动 MCP：{ $error }

## Funlink 页

settings-funlink-section-offers = 连接提议
settings-funlink-enabled = 提议连接正在运行的应用
settings-funlink-detect-games = 检测正在运行的 EDI 游戏
settings-funlink-detect-ofs = 检测正在运行的 OpenFunscripter
settings-funlink-detect-mpv = 检测带 IPC 套接字的 mpv
settings-funlink-detect-devices = 检测插入的 USB 串口设备
settings-funlink-detect-players = 检测已开启网页界面的 VLC 和 MPC
settings-funlink-detect-intiface = 检测正在运行的 Intiface Central
settings-funlink-manual-services = 手动添加新服务
settings-funlink-section-lan = 局域网
settings-funlink-lan = 在局域网中查找应用和设备
settings-funlink-lan-note = 网络中的任何人都可以宣告应用或设备。连接前请核对提议中的地址。
settings-funlink-lan-hosts = 同时询问这些地址
settings-funlink-lan-hosts-placeholder = 192.168.2.40, 10.0.0.7
settings-funlink-lan-search = 重新搜索
settings-funlink-entry-at = { $name }（{ $address }）
settings-funlink-section-ive = IVE
settings-funlink-ive = 转发 IVE 以播放所有轴
settings-funlink-section-announcement = 通知方式
settings-funlink-animate = 为提议卡片添加动画
settings-funlink-sound = 播放提示音
settings-funlink-sound-test = 试听
settings-funlink-sound-test-label = 播放提议提示音
settings-funlink-notify = 显示桌面通知
settings-funlink-section-always = 始终连接
settings-funlink-remember = 下次无需询问直接连接
settings-funlink-no-apps = 没有应用或游戏
settings-funlink-always-entry = 始终连接：{ $name }
settings-funlink-always-remove = 连接 { $name } 前先询问
settings-funlink-section-never = 不再询问
settings-funlink-never = 不再询问
settings-funlink-never-entry = 不再询问：{ $name }
settings-funlink-never-remove = 重新询问 { $name }
