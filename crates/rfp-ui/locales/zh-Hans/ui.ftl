## Source page

ui-source-page-title = 来源
ui-source-settings = 来源设置
ui-source-page-help = 启动应用或游戏即可立即连接。双击磁贴启动，点击铅笔图标重命名或进行设置，右键单击查看更多操作，或将游戏文件夹拖放到此处添加游戏。
ui-source-apps = 应用
ui-source-games = 游戏
ui-source-add = 添加来源
ui-source-add-detail = 播放器、编辑器和服务器
ui-source-add-another = 再添加一个 { $kind }
ui-source-add-none-left = 所有媒体来源均已添加
ui-source-add-edi-game = EDI 游戏…
ui-remove-title = 移除 { $name }？
ui-source-remove-body = 该来源将断开连接，其设置也会被删除。

ui-source-role-video-player = 视频播放器
ui-source-role-vr-player = VR 播放器
ui-source-role-script-editor = 脚本编辑器
ui-source-role-game = 游戏
ui-source-role-browser-sync = 浏览器同步
ui-source-role-built-in-player = 内置播放器
ui-source-role-media-server = 媒体服务器
ui-source-role-web-browser = 网页浏览器
ui-source-role-game-server = 游戏服务器
ui-source-role-motion-input = 运动输入

ui-tile-launch = 启动
ui-tile-launch-again = 再次启动
ui-tile-set-up = 设置
ui-tile-disconnecting = 正在断开连接…
ui-tile-starting = 正在启动…
ui-tile-needs-setup = 需要设置
ui-tile-ready-to-launch = 可以启动
ui-tile-not-connected = 未连接
ui-tile-edit-settings = 编辑设置…
ui-tile-rename = 重命名…
ui-tile-change-icon = 更换图标
ui-tile-change-icon-ellipsis = 更换图标…
ui-tile-choose-icon = 选择图标
ui-tile-default-icon = 使用默认图标
ui-tile-connect-automatically = 自动连接
ui-tile-remove-ellipsis = 移除…
ui-tile-remove-from-sources = 从来源中移除
ui-tile-remove-from-library = 从媒体库移除
ui-tile-remove-from-library-ellipsis = 从媒体库移除…
ui-tile-name = 名称
ui-tile-game-name-placeholder = 游戏名称
ui-tile-wait-for-connection = 请等待当前来源连接完成
ui-tile-icon-unreadable = { $path } 不是可显示的图片
ui-tile-aria = { $name }，{ $status }
ui-tile-edit = 编辑 { $name }
ui-tile-more = { $name } 的更多操作
ui-tile-action-label = { $action } { $name }
ui-file-picker-failed = 无法打开文件选择器：{ $error }

ui-game-add = 添加游戏
ui-game-add-detail = 选择或拖放其文件夹
ui-game-add-searching = 正在查找其 EDI 图库…
ui-game-remove-title = 从媒体库中移除 { $name }？
ui-game-remove-body = 游戏仍保持安装，但其启动设置将被删除。
ui-game-edi-port = EDI 端口
ui-game-edi-port-shared = 所有游戏共用
ui-game-edi-auto-start = 自动启动 EDI
ui-game-edi-auto-connect = 自动连接 EDI

ui-launch-start-app = 启动时同时启动应用
ui-launch-command = 启动命令
ui-launch-command-placeholder = 启动该应用的命令
ui-launch-opens-page = 打开 { $page }
ui-launch-hint-placeholders = %host%、%port%、%password% 和 %url% 代表此来源的地址和密码。
ui-launch-hint-page = 使用默认浏览器或应用打开页面。输入命令可启动其他程序。
ui-launch-hint-command = 当地址为本机时，启动在此电脑上找到的应用。输入命令可用其他方式启动。
ui-launch-hint-missing = 未找到已安装的应用。请输入启动它的命令，或留空以仅连接。


## Navigation and top bar

ui-page-mixer = 混合器
ui-page-source = 来源
ui-page-outputs = 输出
ui-page-plugins = 插件
ui-timeline-empty = 播放带脚本的视频即可查看其热图
ui-top-bar-outputs-active = { $count ->
    [0] 没有活动的输出
   *[other] { $count } 个输出处于活动状态
}
ui-top-bar-resume = 恢复
ui-top-bar-resume-tooltip = 重新连接输出，并恢复被“停止”中断的播放
ui-top-bar-stop-tooltip = 暂停播放并断开所有输出
ui-top-bar-information = 信息
ui-top-bar-cancel-connection = 取消连接
ui-top-bar-connecting = 正在连接
ui-top-bar-disconnecting = 正在断开连接
ui-top-bar-choose-source = 选择来源
ui-top-bar-media-source = 媒体来源，{ $source }
ui-top-bar-no-sources = 未显示任何来源
ui-top-bar-manage-sources = 管理来源…
ui-top-bar-source-hidden = 请在来源页面显示此来源以进行连接
ui-top-bar-source-incomplete = 请在来源页面完成此来源的设置

## Outputs page

ui-output-add = 添加输出
ui-output-add-first = 尚无输出。添加一个以驱动设备。
ui-output-add-detail = 串口、网络、Intiface、The Handy 或录制
ui-output-settings = 输出设置
ui-output-page-help = 输出会将脚本发送到你的设备。打开开关即可连接，在名称下方进行设置，拖动名称可调整顺序，右键单击查看更多操作。
ui-output-connect = 连接 { $name }
ui-output-remove-body = 该输出将断开连接，其设置（包括轴限制）也会被删除。
ui-output-role-serial = 串口设备
ui-output-role-network = 网络设备
ui-output-role-pipe = 命名管道
ui-output-role-recorder = 脚本录制器
ui-output-role-intiface = Intiface 设备

## Side sheets

ui-sheet-media = 媒体
ui-sheet-resize = 调整侧边栏大小
ui-sheet-scan-delay = 扫描延迟
ui-sheet-scan-delay-detail = 首次扫描前的等待时间；需要重启
ui-sheet-scan-interval = 扫描间隔
ui-sheet-scan-interval-detail = 两次扫描运行中应用的间隔
ui-sheet-next-seconds = 未来 { $seconds } 秒
ui-sheet-invert = 反转
ui-sheet-lock-script = 锁定脚本
ui-sheet-lock-script-detail = 媒体更换时保留此脚本
ui-sheet-advanced = 高级
ui-sheet-script = 脚本
ui-sheet-no-script-ahead = 前方没有脚本

ui-axis-no-script = 无脚本
ui-axis-no-motion = 无运动
ui-axis-load-script = 加载脚本…
ui-axis-clear-script = 清除脚本
ui-axis-without-script = 无脚本时
ui-axis-source-tooltip = 脚本和运动：{ $label }
ui-axis-source-label = { $axis } 的脚本和运动，{ $label }

## Mixer

ui-mixer-all-outputs = 所有输出
ui-mixer-limits-of = { $target } 的限制
ui-mixer-limits = 限制
ui-mixer-limits-hint = 拖动手柄或范围条。滚轮移动范围条，Shift+滚轮调整其大小。
ui-mixer-add-output = 添加输出以设置限制
ui-mixer-match-hint = 将所有输出设为 { $output } 的 { $minimum }–{ $maximum }
ui-mixer-mixed-tooltip = 限制不一致。{ $hint }
ui-mixer-mixed-label = 限制不一致，统一
ui-mixer-match = 统一
ui-mixer-axis-settings = 轴设置
ui-mixer-axis-settings-label = { $axis } { $name } 设置
ui-mixer-speed = 速度
ui-mixer-speed-label = { $axis } 速度
ui-mixer-no-output = 无输出
ui-mixer-stop-sending = 停止发送到输出
ui-mixer-send = 发送到输出
ui-mixer-send-to-all = 已发送到部分输出。发送到全部
ui-mixer-invert-script = 反转脚本
ui-mixer-fader-label = { $axis } 限制，{ $minimum }% 到 { $maximum }%
ui-mixer-fader-description = 上下方向键移动上限，按住 Shift 移动下限。Page Up 和 Page Down 步长更大。
ui-mixer-idle = 空闲
ui-launch-timeout = { $name } 启动后一分钟内没有响应。请检查它是否在其设置中的地址上接受连接。
ui-launch-failed = 无法启动 { $name }：{ $error }

## Transport and device view

ui-transport-no-media = 无媒体
ui-transport-offset = 偏移
ui-transport-open-location = 打开媒体所在位置
ui-transport-media-file = 媒体文件
ui-device-caption = 应用输出限制之前的脚本运动
ui-device-reset-view = 重置视图

## Appearance settings

ui-appearance-style-classic = 经典
ui-appearance-style-mixer = 混合器
ui-appearance-interface = 界面
ui-appearance-interface-label = 界面：
ui-appearance-style = 样式
ui-appearance-style-detail = “经典”保留原始布局；“混合器”为当前设计。
ui-appearance-tray = 托盘图标
ui-appearance-tray-label = 托盘图标：
ui-appearance-tray-detail = 从系统托盘显示混合器
ui-appearance-color-and-type = 颜色和字体
ui-appearance-seed = 种子颜色
ui-appearance-seed-label = 种子颜色：
ui-appearance-seed-detail = 所有颜色均由此颜色生成
ui-appearance-seed-invalid = 请以 #rrggbb 格式输入颜色
ui-appearance-choose-seed = 选择种子颜色
ui-appearance-dark = 深色主题
ui-appearance-dark-label = 深色主题：
ui-appearance-font = 字体
ui-appearance-font-label = 字体：
ui-appearance-font-detail = 离开输入框后生效
ui-appearance-font-placeholder = Roboto（内置）
ui-appearance-advanced-colors = 高级颜色
ui-appearance-hide-roles = 隐藏颜色角色
ui-appearance-edit-roles = 编辑颜色角色
ui-appearance-roles-hint = 留空的颜色角色将使用生成的颜色。
ui-appearance-role-placeholder = 自动生成
ui-appearance-not-a-color = 不是有效颜色
ui-appearance-reset-colors = 重置颜色
ui-appearance-classic-note = 经典界面使用“主题”页面。下方的混合器主题也会为托盘弹出窗口着色。
ui-appearance-mixer-theme = 混合器主题
ui-appearance-color-roles = 颜色角色
ui-appearance-classic-roles-hint = 留空的颜色角色将使用由种子颜色生成的颜色。格式为 #rrggbb 或 #rrggbbaa。
ui-appearance-managed-unnamed = 主题文件
ui-appearance-managed-colors-and-font = { $source } 通过 { $path } 提供颜色和字体。请在那里修改；此处不会保存。
ui-appearance-managed-colors = { $source } 通过 { $path } 提供颜色。请在那里修改；此处不会保存。
ui-appearance-managed-font = { $source } 通过 { $path } 提供字体。请在那里修改；此处不会保存。
ui-appearance-managed-nothing = { $source } 通过 { $path } 提供主题。请在那里修改；此处不会保存。

## Doctor

ui-doctor-title = 诊断
ui-doctor-intro = 连接、输入、输出、设置和权限。点击“刷新”以更新快照。
ui-doctor-refresh = 刷新
ui-doctor-check-again = 重新检查
ui-doctor-open-log = 打开调试日志
ui-doctor-open-log-failed = 无法打开日志文件夹：{ $error }
ui-doctor-access-granted = 已授予对 { $path } 的访问权限。
ui-doctor-not-a-serial-port = { $path } 不是 RustyFunPlayer 可以申请访问的串口。
ui-doctor-waiting-for-approval = 正在等待批准…
ui-doctor-allow-access = 立即允许访问
ui-doctor-allow-access-to = 允许访问 { $path }
ui-doctor-add-menu-entry = 添加到菜单
ui-doctor-menu-entry-added = 已将 RustyFunPlayer 添加到应用程序菜单：{ $path }
ui-doctor-menu-entry-failed = 无法添加菜单项：{ $error }
ui-doctor-checking = 正在检查你的系统…
ui-doctor-nothing-to-check = 此系统上没有需要检查的项目。
ui-doctor-summary-fine = 已检查的项目中未发现问题。未使用的连接显示在上方。
ui-doctor-summary-limited = 部分项目存在限制或需要注意。请查看上方的详细信息。
ui-doctor-summary-blocked = { $count } 个项目需要设置。请按照其步骤操作，然后点击“刷新”。

## Settings window

ui-settings-appearance = 外观
ui-settings-managed = 由 Nix 管理：更改仅在本次会话中有效
ui-settings-close = 关闭设置

## Tray

ui-tray-tooltip = 点击查看混合器、播放和输出
ui-tray-show-mixer = 显示混合器
ui-tray-open-window = 打开窗口
ui-tray-stop-all = 停止所有轴
ui-tray-mixed = 不一致

## Plugins and information dialogs

ui-plugins-compile = 编译
ui-plugins-none = 未找到插件。插件从 Plugins 文件夹加载，并在更改后重新编译。
ui-plugins-hint = 插件从 Plugins 文件夹加载，并在更改后重新编译。
ui-about-licenses = 许可证
ui-about-link-label = 原版 MultiFunPlayer 的{ $link }

## Main window

ui-window-resize-failed = 无法应用“允许调整窗口大小”：{ $error }
ui-window-resize-release-failed = 无法允许调整窗口大小：{ $error }
ui-axis-settings-open = 打开轴设置
ui-axis-settings-close = 关闭轴设置

## Classic theme

ui-theme-contrast-low = 低
ui-theme-contrast-medium = 中
ui-theme-contrast-high = 高
ui-theme-spectrum = 饱和度和亮度。使用方向键调整。
ui-theme-hue = 色相
ui-theme-light = 浅色
ui-theme-mid = 中间色
ui-theme-dark = 深色
ui-theme-dark-mode = 深色模式
ui-theme-dark-mode-label = 深色模式：
ui-theme-adjustments = 颜色调整
ui-theme-adjustments-label = 颜色调整：
ui-theme-contrast-label = 对比度：
ui-theme-contrast-ratio = 对比度比值
ui-theme-contrast-ratio-label = 对比度比值：

## First start page

ui-welcome-kicker = 欢迎
ui-welcome-heading = 选择界面布局
ui-welcome-intro = 两种布局功能相同，之后可随时在设置中切换。
ui-welcome-preview-vertical = 竖向
ui-welcome-preview-horizontal = 横向
ui-welcome-classic-tagline = MultiFunPlayer 的原始布局
ui-welcome-classic-point-panels = 来源、媒体、轴和输出面板依次堆叠
ui-welcome-classic-point-window = 紧凑窗口随内容调整大小，可竖向或横向
ui-welcome-classic-point-axes = 各轴以标签页呈现，各带工具栏；数值位于可折叠列表中
ui-welcome-classic-point-settings = 设置在各面板内展开
ui-welcome-classic-point-theme = 浅色主题，一种强调色
ui-welcome-use-classic = 使用经典布局
ui-welcome-mixer-tagline = 围绕各轴打造的控制台
ui-welcome-mixer-point-window = 宽窗口，可自由调整大小
ui-welcome-mixer-point-transport = 播放控制和热图始终显示在顶部
ui-welcome-mixer-point-strips = 每个轴一条通道：范围推子、实时位置和速度
ui-welcome-mixer-point-device = 设备运动的 3D 视图
ui-welcome-mixer-point-pages = 侧边导航切换混合器、来源和输出页面；设置在侧边面板中打开
ui-welcome-mixer-point-theme = 由一种种子色生成的 Material You 配色，默认深色
ui-welcome-use-mixer = 使用混合器布局
