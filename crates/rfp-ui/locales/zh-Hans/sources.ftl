# 媒体来源：来源标签页、菜单和各来源的设置。

## 没有产品名称的来源类型

source-kind-internal = 内置
source-kind-web = 网页
source-kind-intiface-relay = Intiface 中继

## 扫描设置对话框，来源和输出共用

source-scan-delay-label = 扫描延迟：
source-scan-delay = 扫描延迟
source-scan-delay-help =
    应用启动后首次扫描前的延迟。
    需要重启应用。
source-scan-interval-label = 扫描间隔：
source-scan-interval = 扫描间隔

## 来源卡片和菜单

source-toggle-tooltip = 显示或隐藏媒体来源
source-common-settings = 通用设置
source-settings-title = 媒体来源设置
source-details-open = 展开媒体来源详情
source-details-close = 收起媒体来源详情
source-menu-label = 媒体来源
source-add-another = 再添加一个
source-rename-menu = 重命名 { $name }…
source-cancel-connection = 取消连接
source-cancel-connection-to = 取消连接到 { $name }
source-disconnect-named = 断开 { $name } 的连接
source-connect-named = 连接 { $name }
source-endpoint-label = 端点：
source-host = 主机
source-port = 端口

## mpv

source-mpv-auto-start = 自动启动
source-mpv-executable-label = 可执行文件：
source-mpv-executable = MPV 可执行文件
source-mpv-set-endpoint = 设置 IPC 端点
source-mpv-set-path = 设置路径
source-mpv-arguments-label = 参数：
source-mpv-arguments = MPV 参数
source-mpv-endpoint-title = MPV IPC 端点
source-mpv-endpoint = IPC 端点

## OFS、FapLand 和 IVE

source-ofs-linked = 已关联 { $application }
source-ofs-linked-version = 已关联 { $application } { $version }
source-ive-script-from = 脚本来自 { $site }
source-ofs-force-seek-label = 强制跳转：
source-ofs-force-seek = 强制跳转
source-ofs-force-seek-help =
    每次媒体位置变化都立即应用。
    适合在 OFS 中频繁进行小幅跳转时使用。
    启用后需要关闭“跳转时同步”选项。

## 来源名称

source-numbered = { $kind } { $number }
source-rename-title = 重命名 { $name }
source-name = 来源名称
source-rename-hint = 留空则使用默认名称。

## 连接

source-mpv-path-prompt = 设置 mpv 路径
source-file-picker-error = 无法打开文件选择器：{ $error }
source-window-closed = 桌面窗口已关闭

## 网页

source-web-start-page = 起始页
source-web-start-page-label = 网页起始页
source-web-browser = 浏览器
source-web-browser-label = Chromium 可执行文件
source-web-private = 隐私模式
source-web-rate = 播放速率
source-web-rate-label = 网页播放速率
source-web-rate-set = 设置

## 网络播放器

source-endpoint-host = { $source } 主机
source-endpoint-port = { $source } 端口
source-invalid-endpoint = 请输入有效的主机和端口
source-vlc-password-label = 密码：
source-vlc-password = VLC 密码
source-vlc-credential-start-error = 无法开始查找 VLC 凭据：{ $error }
source-vlc-credential-read-error = 无法从系统凭据存储读取 VLC 密码：{ $error }

## 媒体服务器（Emby、Jellyfin、Plex）

source-server-plex-token = Plex 令牌
source-server-api-key-placeholder = API 密钥
source-server-api-key = { $server } API 密钥
source-server-endpoint = { $server } 端点
source-server-account = 账户
source-server-client = 客户端
source-server-select-account = 选择账户
source-server-clear-account = 清除账户
source-server-clear-client = 清除客户端
source-server-refreshing-accounts = 正在刷新账户
source-server-refresh-accounts = 刷新账户
source-server-refreshing-clients = 正在刷新客户端
source-server-refresh = 刷新
source-server-shortcut-no-credential = 请配置媒体服务器快捷键的凭据
source-server-shortcut-no-source = 请先添加媒体服务器来源
source-server-shortcut-no-endpoint = 设置凭据前请先输入媒体服务器端点
source-server-shortcut-changed = 执行快捷键期间媒体服务器设置已更改
source-server-shortcut-closed = 媒体服务器快捷键所在的窗口已关闭
source-server-credential-start-error = 无法启动媒体服务器凭据读取
source-server-credential-read-error = 无法读取媒体服务器凭据
source-server-credential-stopped = 媒体服务器凭据读取已停止
source-server-credential-timed-out = 媒体服务器凭据存储超时
source-server-credential-changed = 查找凭据期间媒体服务器设置已更改
source-server-credential-closed = 媒体服务器凭据所在的窗口已关闭
source-server-refresh-changed = 刷新期间媒体服务器设置已更改
source-server-removed = 媒体服务器来源已被移除
source-server-plex-ambiguous = 多个 Plex 账户同名。请在 Plex 面板中选择账户。

## 内置播放器

source-internal-additional-scripts = 加载附加脚本
source-internal-loop = 循环
source-internal-shuffle = 随机播放
source-internal-previous = 上一个
source-internal-refresh = 刷新播放列表
source-internal-cleanup = 移除缺失的项目
source-internal-clear = 清空播放列表
source-internal-drop = 将脚本拖放到此处
source-internal-playlist = 播放列表
source-internal-position = { $current } / { $total }
source-internal-remove = 从播放列表中移除

## 输入：虚拟串口和 Intiface 中继

input-serial-check = 虚拟 TCode 串口输入
input-serial-mode-pseudo-terminal = 伪终端
input-serial-mode-usb = USB 串口设备
input-serial-detail = 请求：{ $mode }；{ $status }
input-serial-status-device = { $status }；设备 { $device }
input-serial-status-fallback = { $status }；设备 { $device }；USB 不可用，改用伪终端
input-serial-steps = 在输入设置中启用虚拟串口，并将游戏的串口连接指向显示的路径。USB 模式需要内核支持和设备访问权限。
input-relay-check = Intiface 适配器
input-relay-detail = { $status }；配置的端口 { $port }
input-relay-steps = 添加 Intiface 中继来源并连接，然后将游戏指向其本地 WebSocket 端口。
input-clients-check = Intiface 客户端
input-clients-none = 没有已连接的游戏或应用
input-serial-open = 已在 { $path } 打开
input-serial-creating = 正在创建 USB 串口设备…
input-serial-closed = 未打开
input-relay-listening = 正在监听端口 { $port }
input-relay-connected = 端口 { $port }：{ $clients } 已连接
input-relay-not-listening = 未在监听
input-usb-error = 无法打开 USB 串口设备：{ $error }。改用虚拟路径
input-serial-error = 无法打开虚拟串口 { $path }：{ $error }
input-relay-error = Intiface 中继：{ $error }

# Network ports are identifiers; keep digits ungrouped for editing.
input-relay-port-value = { $port }

source-kind-virtual-serial = 虚拟串口 / USB

source-kind-tcode-network = TCode 网络
input-network-check = TCode 网络输入
input-network-detail = { $status }
input-network-steps = 添加 TCode 网络来源，然后将程序的 UDP、TCP 或 WebSocket TCode 设备指向 127.0.0.1 和显示的端口。WebSocket 设备使用 TCP 端口，例如 ws://127.0.0.1:8000/ws。
input-network-udp = UDP { $port }
input-network-tcp = TCP 和 WebSocket { $port }
input-network-listening = 正在监听 { $ports }
input-network-connected = 正在监听 { $ports }；{ $count } 个程序通过 TCP 或 WebSocket 连接
input-network-not-listening = 未在监听
input-network-error = TCode 网络输入：{ $error }
input-network-udp-port = UDP 端口
input-network-tcp-port = TCP 和 WebSocket 端口

## 请求通过 TCode 网络输入或 Intiface 中继移动设备的网页，以及已永久答复的网页。

# $site：不含协议的网页地址，例如 example.com。
web-page-title = { $site } 想要控制你的设备
web-page-detail = 该网页请求通过 TCode 网络输入或 Intiface 中继移动你的设备。
web-page-allow = 允许
web-page-not-now = 暂不
web-page-block = 屏蔽此网站
web-page-allowed = 已允许的网页
web-page-blocked = 已屏蔽的网页
web-page-none = 无
# $site：不含协议的网页地址。
web-page-forget = 忘记 { $site }
