## 快捷键：设置窗口的快捷键页和输入页、手势、触发方式以及已分配动作的值。
## 诸如 Axis::Value::Drive 的动作名称是标识符，不翻译。

shortcut-gesture = 手势
shortcut-shortcut = 快捷键
shortcut-add = 添加快捷键
shortcut-clear-gesture = 清除手势
shortcut-clear-type = 清除快捷键类型
shortcut-start-capture = 开始捕获
shortcut-replace = 替换所选
shortcut-replace-label = 替换所选快捷键
shortcut-copy = 复制快捷键
shortcut-paste = 粘贴快捷键
shortcut-remove = 删除快捷键
shortcut-enable = 启用快捷键
shortcut-name = 名称
shortcut-named-entry = { $trigger }：{ $name }
shortcut-action-count = 动作：{ $count }
shortcut-clipboard-invalid-shortcut = 剪贴板中没有有效的快捷键
shortcut-clipboard-invalid-actions = 剪贴板中没有有效的快捷键动作
shortcut-tab-actions = 动作
shortcut-details = 动作和设置

## 捕获的手势

shortcut-gesture-keyboard = [键盘：{ $keys }]
shortcut-gesture-wayland = [Wayland 全局：{ $name }]
shortcut-gesture-mouse-axis = [鼠标轴：{ $name }]
shortcut-gesture-mouse-button = [鼠标按键：{ $name }]
shortcut-gesture-tcode-axis = [TCode 轴：{ $name }]
shortcut-gesture-tcode-button = [TCode 按键：{ $name }]
shortcut-gesture-gamepad-axis = 用户：{ $slot }  轴：{ $axis }
shortcut-gesture-gamepad-buttons = 用户：{ $slot }  按键：{ $buttons }

shortcut-key-left-ctrl = 左 Ctrl
shortcut-key-right-ctrl = 右 Ctrl
shortcut-key-left-shift = 左 Shift
shortcut-key-right-shift = 右 Shift
shortcut-key-left-alt = 左 Alt
shortcut-key-right-alt = 右 Alt
shortcut-key-left-super = 左 Super
shortcut-key-right-super = 右 Super

shortcut-pad-left-thumb = 左摇杆
shortcut-pad-right-thumb = 右摇杆
shortcut-pad-up = { $stick }上
shortcut-pad-down = { $stick }下
shortcut-pad-left = { $stick }左
shortcut-pad-right = { $stick }右
shortcut-pad-up-left = { $stick }左上
shortcut-pad-up-right = { $stick }右上
shortcut-pad-down-left = { $stick }左下
shortcut-pad-down-right = { $stick }右下
shortcut-pad-left-bumper = 左肩键
shortcut-pad-right-bumper = 右肩键
shortcut-pad-left-trigger = 左扳机
shortcut-pad-right-trigger = 右扳机
shortcut-pad-dpad-up = 方向键上
shortcut-pad-dpad-down = 方向键下
shortcut-pad-dpad-left = 方向键左
shortcut-pad-dpad-right = 方向键右

## Wayland 全局快捷键

shortcut-wayland-native-required = Wayland 全局快捷键需要原生 Wayland 会话
shortcut-wayland-ready = 全局快捷键已可应用
shortcut-wayland-waiting = 正在等待桌面分配全局快捷键…
shortcut-wayland-unavailable = 全局快捷键不可用。{ $error }
shortcut-wayland-disabled = 全局快捷键已禁用
shortcut-wayland-assign-hyprland = 请在 Hyprland 中分配此快捷键。可用 hyprctl globalshortcuts 查看。
shortcut-wayland-registered = 已注册为 { $id }。请在合成器中为其分配按键。
shortcut-wayland-assignment = 桌面分配：{ $key }
shortcut-wayland-unassigned = 桌面尚未为此快捷键分配按键
shortcut-wayland-count = 已向桌面注册 { $count } 个全局快捷键
shortcut-wayland-apply = 应用全局快捷键
shortcut-wayland-copy-id = 复制快捷键 ID
shortcut-wayland-configure = 在桌面设置中配置
shortcut-wayland-session-closed = 桌面关闭了快捷键会话
shortcut-wayland-portal-unavailable = GlobalShortcuts 门户不可用（{ $error }）
shortcut-wayland-register-failed = 无法注册 RustyFunPlayer 桌面 ID（{ $error }）
shortcut-wayland-session-denied = 桌面拒绝了全局快捷键会话
shortcut-wayland-missing-session = 缺少快捷键会话句柄
shortcut-wayland-unexpected-session = 全局快捷键会话句柄异常
shortcut-wayland-description = RustyFunPlayer 快捷键（{ $trigger }）
shortcut-wayland-denied = 全局快捷键分配已取消或被拒绝
shortcut-wayland-failed = 桌面无法分配全局快捷键
shortcut-wayland-missing-assignments = 缺少快捷键分配信息
shortcut-wayland-open-failed = 无法打开桌面快捷键设置（{ $error }）
shortcut-wayland-stopped = 全局快捷键门户已停止响应
shortcut-wayland-request-closed = 桌面关闭了全局快捷键请求
shortcut-wayland-unexpected-request = 全局快捷键请求句柄异常

## 触发方式

shortcut-trigger-button-press = 按键按下
shortcut-trigger-button-release = 按键松开
shortcut-trigger-button-click = 按键点击
shortcut-trigger-button-hold = 按键长按
shortcut-trigger-axis-threshold = 轴阈值
shortcut-trigger-axis-drive = 轴驱动
shortcut-trigger-axis-offset = 轴偏移
shortcut-drive-absolute = 绝对
shortcut-drive-relative = 相对
shortcut-drive-positive = 仅正向相对
shortcut-drive-negative = 仅负向相对
shortcut-drive-joystick = 摇杆相对
shortcut-threshold-rising = 上升
shortcut-threshold-falling = 下降
shortcut-threshold-both = 双向
shortcut-offset-absolute = 绝对
shortcut-offset-joystick = 摇杆绝对
shortcut-hold-on-release = 松开时
shortcut-hold-while-holding = 按住期间
shortcut-invert = 反转
shortcut-trigger-value = 触发值
shortcut-mode = 模式
shortcut-speed = 速度
shortcut-invoke-type = 调用方式
shortcut-click-count = 点击次数
shortcut-max-click-interval = 最大点击间隔
shortcut-min-duration = 最短时长
shortcut-max-duration = 最长时长

## 已分配和可用的动作

shortcut-filter-actions = 筛选动作
shortcut-enable-action = 启用动作
shortcut-configure = 配置
shortcut-configure-action = 配置动作
shortcut-move-up = 上移
shortcut-move-down = 下移
shortcut-remove-action = 删除动作
shortcut-resize-actions = 调整已分配动作与动作搜索的大小
shortcut-copy-actions = 复制动作
shortcut-paste-actions = 粘贴动作
shortcut-assign-action = 分配动作
shortcut-summary-true = 是
shortcut-summary-false = 否
shortcut-summary-points = { $count } 个点
shortcut-runner-stopped = 快捷键动作执行器已停止
shortcut-absolute-path-required = 请在快捷键中设置脚本文件的绝对路径

## 动作的值

shortcut-value = 值
shortcut-value-offset = 值偏移
shortcut-duration = 时长
shortcut-position = 位置
shortcut-offset = 偏移
shortcut-index = 索引
shortcut-chapter-index = 章节索引
shortcut-bookmark-index = 书签索引
shortcut-minimum-skip = 最小跳过
shortcut-octaves = 倍频程
shortcut-persistence = 持续度
shortcut-lacunarity = 间隙度
shortcut-auto-skip-hint = 相对脚本开头的偏移
shortcut-target = 目标
shortcut-target-axis = 目标轴
shortcut-source-axis = 来源轴
shortcut-input-axis = 输入轴
shortcut-skip-gap-hint =
    检查间隙的目标轴脚本
    留空则检查所有脚本
shortcut-link-priority-hint =
    启用后，链接优先于
    自动加载的脚本
shortcut-select = 选择
shortcut-select-axis = 选择轴
shortcut-clear = 清除
shortcut-clear-target-axis = 清除目标轴
shortcut-clear-field = 清除{ $label }
shortcut-loop-start-offset = 起点偏移
shortcut-loop-end-offset = 终点偏移
shortcut-loop-start-position = 起点位置
shortcut-loop-end-position = 终点位置
shortcut-loop-start-hint = 当前媒体位置之前的秒数
shortcut-loop-end-hint = 当前媒体位置之后的秒数
shortcut-message = 消息
shortcut-target-shortcut-name = 目标快捷键名称
shortcut-increase = 增加
shortcut-decrease = 减少

shortcut-device-id = 设备 ID
shortcut-absolute-script-path = 脚本绝对路径
shortcut-script-path-hint = 单轴脚本会加载到所选轴上。
shortcut-script-path = 脚本路径
shortcut-media-path = 媒体路径
shortcut-arguments = 参数
shortcut-uri = URI
shortcut-uri-hint = OFS WebSocket URI
shortcut-endpoint = 端点
shortcut-endpoint-hint = IP或主机:端口
shortcut-server-endpoint-hint = 协议://IP或主机:端口
shortcut-account-name = 账户名
shortcut-file-name-path = 文件名/路径
shortcut-chapter-name = 章节名称
shortcut-bookmark-name = 书签名称

shortcut-connection-key = 连接密钥
shortcut-token = 令牌
shortcut-api-key = API 密钥
shortcut-key-handy-reference-failed = 无法分配 Handy 密钥引用
shortcut-key-server-reference-failed = 无法分配媒体服务器快捷键密钥引用
shortcut-key-save-handy-failed = 无法将 Handy 快捷键密钥保存到凭据存储
shortcut-key-save-failed = 无法将快捷键密钥保存到凭据存储

shortcut-enable-auto-connect = 启用自动连接
shortcut-auto-skip-enabled = 已启用自动跳到脚本开头
shortcut-enable-shuffle = 启用随机播放
shortcut-enable-looping = 启用循环
shortcut-enable-load-additional-scripts = 启用加载附加脚本
shortcut-flag-request-sync = 请求同步
shortcut-flag-bypass-all = 全部旁路
shortcut-flag-bypass-script = 旁路脚本
shortcut-flag-bypass-motion-provider = 旁路运动生成器
shortcut-flag-bypass-transition = 旁路自定义过渡
shortcut-flag-lock-axis = 锁定轴
shortcut-flag-invert-script = 反转脚本
shortcut-flag-link-priority = 链接优先
shortcut-flag-speed-limit-enabled = 已启用速度限制
shortcut-flag-auto-home-enabled = 已启用自动归位
shortcut-flag-auto-home-inside-script = 脚本内自动归位
shortcut-flag-fill-gaps = 填补间隙
shortcut-flag-update-when-paused = 暂停时更新运动生成器
shortcut-flag-update-without-script = 无脚本时更新运动生成器
shortcut-flag-lock-axes = 锁定所有轴
shortcut-flag-sync-media-resource = 已启用媒体资源变化时同步
shortcut-flag-sync-script-resource = 已启用脚本资源变化时同步
shortcut-flag-sync-play-pause = 已启用媒体播放/暂停时同步
shortcut-flag-sync-seek = 已启用媒体跳转时同步
shortcut-flag-sync-auto-home = 已启用自动归位开始/结束时同步

## 动作的选项

shortcut-interpolation = 插值
shortcut-interpolation-type = 插值类型
shortcut-pattern = 模式
shortcut-smart-limit-mode = 智能限制模式
shortcut-motion-provider = 运动生成器
shortcut-choice-triangle = 三角波
shortcut-choice-sine = 正弦波
shortcut-choice-double-bounce = 双重弹跳
shortcut-choice-sharp-bounce = 急速弹跳
shortcut-choice-saw = 锯齿波
shortcut-choice-square = 方波
shortcut-provider-custom-curve = 自定义曲线
shortcut-provider-looping-script = 循环脚本
shortcut-provider-random = 随机

## 输入页

shortcut-input-mouse = 鼠标
shortcut-input-gamepad = 游戏手柄
shortcut-input-logging = 日志
shortcut-input-enable-logging = 启用日志
shortcut-mouse-zone-width = 鼠标区域宽度
shortcut-mouse-zone-height = 鼠标区域高度
shortcut-mouse-wheel-width = 滚轮区域宽度
shortcut-mouse-wheel-height = 滚轮区域高度
shortcut-mouse-update-rate = 鼠标轴更新频率
shortcut-unit-steps = 格
shortcut-gamepad-right-dead-zone = 右摇杆死区
shortcut-gamepad-left-dead-zone = 左摇杆死区
shortcut-gamepad-trigger-dead-zone = 扳机死区
shortcut-increase-field = 增加{ $label }
shortcut-decrease-field = 减少{ $label }
