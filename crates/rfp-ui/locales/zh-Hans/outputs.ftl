# 输出：串口、网络、文件、Buttplug 与 The Handy 输出，其面板、更新设置、
# 范围以及已连接的 TCode 设备。

## 输出类型。

output-kind-serial = 串口
output-kind-file = 文件
output-kind-pipe = 管道

## 已连接的 TCode 设备。

output-device-not-identified = 未识别
output-device-not-connected = 未连接
output-device-description = 设备：{ $description }
output-device-identify = 识别
output-device-identify-tooltip = 向设备查询其名称、TCode 版本和已保存的范围
output-device-use-ranges = 使用设备范围
output-device-use-ranges-tooltip = 应用设备上保存的范围偏好
output-device-save-ranges = 将范围保存到设备
output-device-save-ranges-tooltip = 将这些输出范围存储为设备的偏好
output-device-saved-ranges = 已保存：{ $ranges }

## 各输出共用的更新设置。

output-additional-elapsed-label = 额外经过时间：
output-additional-elapsed = 额外经过时间
output-additional-elapsed-help =
    将每条命令的持续时间延长此数值。
    这可以平滑由抖动引起的卡顿。
    仅在每条命令都发送经过时间时可用。
output-update-settings = 更新设置

## 输出标签页和添加输出菜单。

output-tab = { $name } { $index }
output-remove = 移除输出
output-remove-accessible = 移除输出 { $output }
output-add = 添加输出
output-add-new = 新建
output-common-settings = 通用设置
output-target-settings = 输出目标设置
output-update-type = 更新类型：
output-update-rate-accessible = { $name } 更新率
output-polled-error-label = 误差：
output-polled-error = 误差：{ $error }
output-stop-on-pause = 暂停时停止设备（DSTOP）
output-stop-on-pause-tooltip = 播放暂停或停止，或输出断开连接时，立即冻结所有轴

## 串口输出。

output-serial-choose-port = 选择端口
output-serial-port-placeholder = 串口
output-serial-select-port = 请选择串口
output-serial-cubic-moves = 三次曲线移动（TCode 0.4）
output-serial-cubic-moves-tooltip = 三次曲线移动要求设备到达时间有上限。串口流控制可能会无限期延迟一帧。
output-serial-settings = 串口设置
output-serial-port = 串口
output-serial-select-port-tooltip = 选择端口
output-serial-refresh-ports = 刷新端口

## 串口线路设置。

output-serial-line-settings = 串口线路设置
output-serial-advanced-settings = 高级设置
output-serial-line-unsupported = 不支持的串口线路设置
output-serial-baud-rate-label = 波特率：
output-serial-baud-rate = 波特率
output-serial-standard-baud-rates = 标准波特率
output-serial-parity-label = 校验位：
output-serial-parity-none = 无
output-serial-parity-odd = 奇校验
output-serial-parity-even = 偶校验
output-serial-parity-mark = 标记校验
output-serial-parity-space = 空格校验
output-serial-stop-bits-label = 停止位：
output-serial-stop-bits-one = 1
output-serial-stop-bits-two = 2
output-serial-stop-bits-one-point-five = 1.5
output-serial-data-bits-label = 数据位：
output-serial-data-bits = 数据位
output-serial-handshake-label = 握手：
output-serial-handshake-none = 无
output-serial-handshake-xon-xoff = XON/XOFF
output-serial-handshake-rts = RTS
output-serial-handshake-rts-xon-xoff = RTS 与 XON/XOFF
output-serial-enable-dtr-label = 启用 DTR：
output-serial-enable-dtr = 启用 DTR
output-serial-enable-rts-label = 启用 RTS：
output-serial-enable-rts = 启用 RTS
output-serial-read-timeout-label = 读取超时：
output-serial-read-timeout = 读取超时
output-serial-write-timeout-label = 写入超时：
output-serial-write-timeout = 写入超时
output-serial-preserve-pins = 保留 DTR/RTS
output-serial-refresh-cancelled = 串口刷新已取消
output-serial-refresh-timed-out = 串口刷新超时
output-serial-refresh-failed = 串口刷新进程退出，状态：{ $status }。{ $diagnostic }

## 网络输出。

output-network-invalid-endpoint = 请输入输出主机和 1 到 65535 之间的端口
output-network-invalid-port = 请输入 1 到 65535 之间的输出端口
output-network-invalid-websocket-host = 请输入 WebSocket 主机
output-network-invalid-websocket-port = 请输入 1 到 65535 之间的 WebSocket 端口
output-network-host-placeholder = IP/主机
output-network-port-placeholder = 端口
output-network-path-placeholder = 路径
output-network-pipe-placeholder = 管道名称
output-network-smooth-moves = 平滑移动（TCode 0.4）
output-network-smooth-moves-tooltip = 向设备查询其 TCode 版本，并在脚本换向处缓入缓出
output-network-smooth-moves-pipe = 管道无法读取设备的 TCode 版本
output-network-pipe-name-label = 管道名称：
output-network-endpoint-label = 端点：
output-network-pipe-name = 管道名称
output-network-host-accessible = { $name } 主机
output-network-port-accessible = { $name } 端口
output-network-websocket-scheme = WebSocket 协议
output-network-websocket-host = WebSocket 主机
output-network-websocket-port = WebSocket 端口
output-network-websocket-path = WebSocket 路径和查询

## 输出工具栏。

output-connect-accessible = 连接 { $name }
output-disconnect-accessible = 断开连接 { $name }
output-settings-accessible = { $name } 设置

## 文件输出。

output-file-set-directory = 设置输出目录
output-file-directory-not-utf8 = 无法将文件夹路径保存为 UTF-8
output-file-folder-path = 文件夹路径
output-file-select-folder = 选择文件夹
output-file-settings = 文件设置
output-file-fixed-update = 固定更新
output-file-format-label = 输出格式：
output-file-format = 输出格式
output-file-directory-label = 输出目录：
output-file-directory = 输出目录
output-file-clear-directory = 清除输出目录
output-collapse = 折叠
output-expand = 展开

## Buttplug 输出。

output-buttplug-toggle-scan = 切换扫描
output-buttplug-average = 平均：{ $rate }
output-buttplug-jitter = 抖动：{ $rate }
output-buttplug-polled-update = 轮询更新
output-buttplug-fixed-update-mode = 固定更新
output-buttplug-polled-update-mode = 轮询更新
output-buttplug-endpoint = Buttplug 端点
output-buttplug-device-map = 设备映射
output-buttplug-axes = 轴
output-buttplug-connected-devices = 已连接的设备
output-buttplug-actuator-types = 执行器类型
output-buttplug-indices = 索引
output-buttplug-device-label = 设备：
output-buttplug-actuator-label = 执行器：
output-buttplug-update-label = 更新：
output-buttplug-update-mode = 更新模式
output-buttplug-clear = 清除

## The Handy 输出。

output-handy-builtin-application-id = 内置应用 ID
output-handy-application-id = 应用 ID
output-handy-connection-key = 连接密钥
output-handy-credentials-unreadable = 无法从凭据存储中读取 Handy 凭据
output-handy-credentials-invalid = 已保存的 Handy 凭据无效
output-handy-credential-reader-failed = 无法启动 Handy 凭据读取器
output-handy-credential-store-timed-out = Handy 凭据存储超时
output-handy-credential-reader-stopped = Handy 凭据读取器已停止
output-handy-source-axis-detail = 来源轴 { $axis }
output-handy-connection-key-accessible = Handy 连接密钥
output-handy-application-id-accessible = Handy 应用 ID
output-handy-custom-application = 使用自定义应用 ID
output-handy-custom-application-tooltip = 不设置时使用内置应用 ID
output-handy-builtin-application-hint = 可选。留空则使用内置应用 ID。
output-handy-source-axis = 来源轴
output-handy-source-axis-label = 来源轴：
output-handy-mode = 模式
output-handy-mode-label = 模式：
output-handy-hssp-upload = HSSP 会将所选脚本临时上传到 Handy Hosting。对于 EDI 游戏，它会一次性上传所选变体的所有场景，因此场景开始时无需等待上传。
output-handy-hsp-hint = HSP 会提前读取脚本，使动作与视频保持同步。实时输入、运动生成器和智能限制会延迟约一秒到达设备。跳转或暂停会重新开始传输。
output-handy-hdsp-hint = HDSP 会在每个动作发生时立即发送，因此当到 Handy 服务器的连接较慢时，动作可能会卡顿。HSP 更流畅。
output-handy-script-synchronization = 脚本同步
output-handy-requests = 请求数：{ $count }
output-handy-select = 选择

## 输出工作线程与设备输入。

output-unknown-playback-axis = 未知的播放轴 { $axis }
output-playback-stopped = 播放工作线程已停止；TCode 输出已停止
output-input-pressed = { $name }：已按下
output-input-released = { $name }：已松开
output-input-axis = { $name }：{ $value }

## 输出快捷键动作的设置。

output-shortcut-value = 值
output-shortcut-value-offset = 值偏移
output-shortcut-value-limit = 值限制
output-shortcut-minimum-limit = 最小值限制
output-shortcut-maximum-limit = 最大值限制

## 轴标签页与轴数值。

axis-values = 轴数值
axis-values-close = 关闭轴数值
axis-values-open = 打开轴数值
axis-status-link-axis = 关联轴：
axis-status-motion-provider = 运动生成器：
axis-status-speed-limit = 速度限制：
axis-status-smart-limit = 智能限制：
axis-status-override = 覆盖
axis-status-bypass = 绕过
axis-status-active = 活动
