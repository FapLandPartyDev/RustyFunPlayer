## 兼容性检查：系统允许 RustyFunPlayer 做什么，以及如何放开被阻止的功能。

compat-state-ready = 就绪
compat-state-limited = 受限
compat-state-blocked = 需要设置
compat-state-idle = 未使用
compat-status-connecting = 正在连接
compat-status-disconnecting = 正在断开连接
compat-status-no-device = 无设备
compat-status-read-only = 只读
compat-status-not-in-menu = 不在菜单中

compat-section-session = 当前会话
compat-section-devices = 设备
compat-section-games = 游戏和应用
compat-section-desktop = 桌面
compat-section-storage = 存储

## 当前会话

compat-source-title = 游戏/媒体来源
compat-source-step = 在“来源”页面选择一个游戏或媒体来源并连接。虚拟串口和 Intiface 客户端在下方单独列出。
compat-outputs-title = 输出连接
compat-outputs-detail = 已连接 { $connected } 个；已配置 { $configured } 个
compat-outputs-step = 在“输出”页面添加或连接输出。输入接收动作；输出将其发送到你的设备。
compat-output-title = 输出
compat-output-no-target = 未选择目标
compat-output-detail = { $output }：{ $target }
compat-output-detail-rate = { $output }：{ $target }；每秒更新 { $rate } 次
compat-scripts-title = 脚本
compat-scripts-detail = { $total } 个轴中有 { $loaded } 个已加载脚本
compat-scripts-step = 媒体播放需要加载脚本。游戏和实时输入无需脚本即可提供动作。
compat-playback-title = 媒体播放
compat-playback-paused = 已暂停；速度 { $speed }×；全局偏移 { $offset } 秒
compat-playback-playing = 正在播放；速度 { $speed }×；全局偏移 { $offset } 秒
compat-device-config-title = 设备配置
compat-device-config-detail = 无法使用已保存的设备配置。
compat-device-config-step = 请在设置中选择有效的设备配置。
compat-errors-title = 最近的错误
compat-errors-none = 本次会话没有报告错误
compat-errors-step = 这些是历史错误，可能已经解决。打开调试日志文件夹查看详情。
compat-logging-title = 调试日志
compat-logging-detail = 级别：{ $level }；界面事件：{ $ui }；JSON 事件：{ $json }；文件夹：{ $folder }
compat-logging-unavailable = 不可用
compat-logging-step = 复现问题前，请在“常规”设置中设置日志级别。“打开调试日志”会打开包含 application.log 和轮转日志的文件夹。

## 设备访问

compat-relogin-step = 你的账户已在 { $group } 组中，但本次会话在加入该组之前就已开始。请注销后重新登录，或重新启动计算机。
compat-join-group-nixos = 在 NixOS 配置中将你的账户加入 { $group } 组，运行 nixos-rebuild switch，然后注销并重新登录：
compat-join-group = 将你的账户加入 { $group } 组，然后注销并重新登录：
compat-serial-title = 串口访问
compat-serial-none = 未连接 USB 串口设备
compat-serial-impact = 串口输出无法连接到此设备。
compat-serial-seat-step = 使用 RustyFunPlayer 的 NixOS 模块，让当前桌面会话的用户访问 USB 串口设备。运行 nixos-rebuild switch 后无需加入组或重新登录：
compat-serial-group-step = 或者将你的账户加入 { $group } 组，然后注销并重新登录：
compat-serial-grant-step = 或者立即允许访问。系统会要求输入管理员密码，访问权限持续到设备拔出或计算机重新启动。
compat-serial-ask-admin = 请向管理员申请此设备的读写权限，或安装 polkit 和 acl，以便 RustyFunPlayer 自行申请。
compat-gamepad-title = 游戏手柄
compat-gamepad-none = 未连接游戏手柄
compat-gamepad-impact = 游戏手柄快捷键对这些控制器没有响应。
compat-gamepad-session-step = 桌面会话会让其用户访问控制器。请从本地图形登录启动 RustyFunPlayer，而不是通过 SSH 或远程桌面。
compat-gamepad-group-step = 如果它已经在那里运行，加入 { $group } 组也可以。但这样你启动的每个程序都能读取所有键盘和鼠标。

## 桌面

compat-shortcuts-title = 全局快捷键
compat-shortcuts-xorg = X11 键盘和鼠标
compat-shortcuts-portal = 键盘通过桌面门户，鼠标仅限应用窗口内
compat-shortcuts-no-portal = 没有支持全局快捷键的桌面门户
compat-shortcuts-impact = 键盘快捷键仅在 RustyFunPlayer 窗口获得焦点时有效。
compat-shortcuts-backend-step = 你的桌面需要一个支持全局快捷键的 xdg-desktop-portal 后端。KDE Plasma、GNOME 48 及更高版本和 Hyprland 都提供。
compat-shortcuts-nixos-step = 在 NixOS 配置中启用 { $package }，重新构建，然后重新登录：
compat-shortcuts-install-step = 从你的发行版安装 { $package }，然后重新登录。
compat-window-title = 窗口位置
compat-window-xorg = 置顶和窗口位置
compat-window-wayland = 由 Wayland 合成器放置窗口
compat-window-impact = 无法置顶，也无法恢复窗口位置。
compat-window-step = 使用合成器的窗口规则让 RustyFunPlayer 保持置顶或固定位置。匹配此应用 ID：
compat-menu-title = 应用程序菜单
compat-menu-ready = 菜单已列出此 AppImage
compat-menu-missing = 没有启动此 AppImage 的菜单项
compat-menu-moved = 菜单项启动的 AppImage 已被移动
compat-menu-impact = 应用程序菜单中没有 RustyFunPlayer，且 Wayland 全局快捷键不会被记住。
compat-menu-step = 为当前用户添加此 AppImage 的菜单项和图标。如果想把 AppImage 放在别处，请先移动它。
compat-menu-bad-path = AppImage 路径无法写入菜单项。
compat-menu-no-data-home = XDG_DATA_HOME 和 HOME 都没有指定存放菜单项的文件夹。
compat-tray-title = 托盘图标
compat-tray-off = 已在界面设置中关闭
compat-tray-shown = 面板会显示它
compat-tray-no-host = 没有正在运行的托盘宿主
compat-tray-impact = 托盘图标不会出现。
compat-tray-step = 你的面板需要 StatusNotifierItem 托盘，例如 Waybar 的托盘模块、KDE Plasma 的系统托盘或 GNOME 上的 AppIndicator 扩展。
compat-notify-title = 桌面通知
compat-notify-running = 通知服务正在运行
compat-notify-none = 没有正在运行的通知服务
compat-notify-impact = 不会显示有关 Funlink 提示和检测到的游戏的通知。
compat-notify-step = 随会话启动一个通知守护进程，例如 mako、dunst 或 SwayNC，或使用桌面自带的通知服务。
compat-bus-timeout = 会话总线没有响应
compat-bus-unavailable = D-Bus 会话总线不可用
compat-bus-step = D-Bus 报告：{ $error }。请从提供会话总线的桌面会话启动 RustyFunPlayer。

## 存储

compat-password-title = 密码存储
compat-password-running = Secret Service
compat-password-activatable = Secret Service，需要时启动
compat-password-none = 没有正在运行的 Secret Service
compat-password-impact = 无法保存 VLC、媒体服务器、The Handy 和快捷键动作的密码与密钥。
compat-password-step = 安装一个 Secret Service 提供程序，例如 GNOME Keyring 或启用 Secret Service 集成的 KeePassXC，并随会话启动。
compat-settings-title = 设置存储
compat-settings-managed = 由 Nix 配置管理
compat-settings-managed-impact = 在应用中所做的更改只保留到应用关闭。
compat-settings-managed-step = 在 NixOS 或 Home Manager 配置的 programs.rustyfunplayer.settings 中更改设置，然后重新构建。
compat-settings-not-saved = 设置不会保存
compat-settings-lost-impact = RustyFunPlayer 关闭时，设置更改会丢失。
compat-settings-chown-step = 将设置文件夹的所有权交还给你的账户：

## 游戏和应用

compat-sandbox-flatpak = Flatpak 沙盒
compat-sandbox-snap = Snap 沙盒
compat-sandbox-container = 容器
compat-detector-outside-step = { $sandbox }无法看到在其外部启动的程序。请在其外部运行游戏检测器，并随会话启动：
compat-detector-native-step = 或者以原生软件包安装 RustyFunPlayer，而不是安装在{ $sandbox }中。
compat-detection-title = 游戏、应用和设备检测
compat-detection-impact = 找不到正在运行的 EDI 游戏、OpenFunscripter 和 mpv 等应用以及 USB 设备，因此 RustyFunPlayer 无法提示它们。
compat-detection-off = 已在 Funlink 设置中关闭
compat-detection-sandboxed = { $sandbox }隐藏了其外部的程序
compat-detector-child = 检测器由 RustyFunPlayer 启动
compat-detector-running = 检测器已为你的账户运行
compat-detector-missing = 游戏检测器未运行
compat-detector-install-step = RustyFunPlayer 会从自身所在文件夹或 PATH 启动 rustyfunplayer-detect。请将其与 RustyFunPlayer 一起安装，或将 RFP_DETECTOR 设为其路径，然后重新启动 RustyFunPlayer。
compat-detector-log-step = 无法启动时，程序日志会说明原因。
compat-detection-partial = 只能读取你的 { $visible } 个进程中的 { $readable } 个，{ $detector }
compat-detection-namespace-impact = 可能找不到 RustyFunPlayer 用户命名空间之外的游戏。
compat-detection-namespace-step = RustyFunPlayer 运行在自己的用户命名空间中，这是沙盒或容器启动它的方式。请直接从桌面会话启动它，或在那里运行游戏检测器。
compat-detection-ready = 可读取 /proc 中你的程序，{ $detector }
compat-proc-none = /proc 未列出你的其他程序
compat-proc-mount-step = /proc 的挂载选项为 { $options }。请以列出你自己进程的方式挂载它。
compat-proc-hidden = /proc 隐藏了你的程序的详细信息
compat-proc-policy-step = AppArmor、SELinux 等安全策略或加固的服务阻止 RustyFunPlayer 读取 /proc 中你的程序的 exe、cwd 和 environ。查找其拒绝记录：
compat-proc-ptrace-step = 为 RustyFunPlayer 和 rustyfunplayer-detect 授予 ptrace 读取权限，读取这些文件需要该权限。
compat-funlink-title = Funlink 连接
compat-funlink-off = Funlink 已关闭
compat-funlink-not-listening = Funlink 未在监听
compat-funlink-announce-impact = 应用和 EDI 游戏无法向 RustyFunPlayer 通告自己。
compat-funlink-ports-step = Funlink 在 { $first } 到 { $last } 之间的第一个空闲端口上监听，但这些端口都被其他程序占用。请关闭其中一个程序，或在环境变量 { $variable } 中指定一个空闲端口，然后重新启动 RustyFunPlayer。
compat-funlink-listening-private = 正在 localhost:{ $port } 上监听，仅限你自己的程序
compat-funlink-subset-pid = /proc 以 subset=pid 挂载，这会隐藏 /proc/net。请不带该选项挂载。
compat-funlink-hidden-tcp = 沙盒或安全策略隐藏了 /proc/net/tcp。请允许 RustyFunPlayer 读取它。
compat-funlink-listening = 正在 localhost:{ $port } 上监听
compat-funlink-others-impact = RustyFunPlayer 无法判断连接者是谁，因此这台计算机上其他用户的程序也能通告自己。
compat-funlink-lan-title = 局域网上的 Funlink
compat-funlink-lan-off = 不查找其他计算机上的应用和设备
compat-funlink-lan-enable-step = 要查找它们，请在 Funlink 设置中打开“在局域网中查找应用和设备”。
compat-funlink-lan-listening = 正在监听 UDP 端口 { $beacon } 和 { $mdns }。已发现的应用和设备：{ $peers }。直接询问的地址：{ $hosts }。
compat-funlink-lan-failed = 无法在局域网上监听：{ $error }
compat-funlink-lan-impact = 无法发现其他计算机上的应用和设备。
compat-funlink-lan-port-step = 可能有其他程序占用了 UDP 端口 { $port }。请关闭它，或在环境变量 { $variable } 中指定其他端口，然后将该设置关闭再打开。
compat-funlink-lan-firewall-step = 如果找不到任何内容，请让防火墙接受 UDP 端口 { $beacon } 和 { $mdns }。在 NixOS 上，请设置 programs.rustyfunplayer.funlinkLan.openFirewall。
compat-edi-title = EDI 游戏端口
compat-edi-impact = EDI 无法在此端口上启动，因此游戏无法连接到 RustyFunPlayer。
compat-edi-listening = 游戏可通过 localhost:{ $port } 连接到 RustyFunPlayer
compat-edi-choose-step = 在 EDI 来源设置或 programs.rustyfunplayer.settings.edi.port 中选择 { $from } 及以上的端口，例如 5000。
compat-edi-privileged = 端口 { $port } 需要管理员权限
compat-edi-free = localhost:{ $port } 空闲，可供游戏使用
compat-edi-in-use = 另一个程序正在使用端口 { $port }
compat-edi-find-step = 查找使用该端口的程序：
compat-edi-close-step = 关闭该程序，或在 EDI 来源设置中选择其他端口。在固定端口上调用 EDI 的游戏需要使用那个端口。
compat-edi-error = 端口 { $port }：{ $error }
compat-update-title = 应用版本
compat-update-unavailable = 此构建未配置更新仓库，无法检查最新版本。
compat-update-invalid-version = 此构建的版本无法与已发布版本比较。
compat-update-newer = 已安装：{ $current }。有新版本可用：{ $latest }。
compat-update-upgrade = 请通过软件包管理器或下方的发布页面更新。此检查使用你选择的更新通道。
compat-update-current = 版本 { $current } 已是所选更新通道的最新版本。
compat-update-failed = 无法检查已发布版本。请检查网络连接并刷新重试。
compat-macos-serial-step = macOS 允许所有用户打开 USB 串口设备。请拔下设备后重新插入，并确认没有其他应用占用它。
compat-macos-input-ready = 通过“输入监控”读取键盘和鼠标
compat-macos-input-blocked = 未允许“输入监控”
compat-macos-location-title = 应用位置
compat-macos-location-impact = macOS 从临时的只读副本运行此应用，退出后会忘记其权限。
compat-macos-location-step = 请将 RustyFunPlayer 拖入“应用程序”文件夹，并从那里打开。
compat-macos-location-unbundled = 不在应用包中
