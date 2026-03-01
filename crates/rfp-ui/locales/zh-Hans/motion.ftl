## Settings and their summaries

motion-bypass = 旁路
motion-link-to-axis = 链接到轴
motion-without-script = 无脚本运动
motion-smart-limit = 智能限制
motion-speed-limit = 速度限制
motion-interpolation = 插值
motion-auto-home = 自动归位
motion-summary-bypass-script = 脚本
motion-summary-bypass-motion = 运动
motion-summary-bypass-transition = 过渡
motion-summary-link-priority = { $axis }，优先
motion-summary-smart-limit = 来自 { $axis }
motion-summary-speed-limit = { $speed }/秒
motion-summary-auto-home = { $delay } 秒后到 { $target }

## Numeric fields

motion-field-speed-limit = 限制：
motion-field-home-delay = 延迟：
motion-field-home-duration = 时长：
motion-field-target = 目标值：
motion-field-offset = 偏移：
motion-field-minimum-gap = 最短空隙时长
motion-field-provider-speed = 速度：
motion-field-octaves = 倍频程：
motion-field-persistence = 持续度：
motion-field-lacunarity = 间隙度：
motion-field-curve-duration = 时长：
motion-unit-units-per-second = 单位/秒
motion-invalid-value = { $field }请输入支持范围内的有限数值
motion-increase = 增加
motion-decrease = 减少
motion-selection-accessible = { $label }，{ $value }
motion-selection-clear = 清除{ $label }

## Script file, offset and scale

motion-script-file = 文件
motion-script-file-label = 文件：
motion-script-offset = 偏移
motion-script-scale = 缩放
motion-script-scale-label = 缩放：
motion-script-scale-accessible = 脚本缩放
motion-script-scale-reset = 双击重置为 { $percent }

## Speed limit and auto-home

motion-enabled-label = 已启用：
motion-speed-limit-help =
    1 单位等于轴值从 0% 变到 100%
    或从 100% 变到 0%
motion-seconds-per-unit = { $seconds } 秒/单位
motion-home-inside-script-label = 脚本内自动归位：
motion-home-inside-script = 脚本内自动归位

## Bypass

motion-bypass-all = 全部旁路
motion-bypass-disable-all = 全部禁用
motion-bypass-disable-all-accessible = 禁用所有旁路
motion-bypass-clear-all = 全部清除
motion-bypass-label = 旁路：
motion-bypass-script = 脚本
motion-bypass-script-label = 脚本：
motion-bypass-motion-provider = 运动生成器
motion-bypass-motion-provider-label = 运动生成器：
motion-bypass-transition = 自定义过渡
motion-bypass-transition-label = 自定义过渡：

## Link

motion-link-script = 链接脚本
motion-link-target = 目标：
motion-link-target-accessible = 链接目标
motion-link-clear-target = 清除链接目标
motion-link-priority = 优先
motion-link-priority-help =
    启用后，链接优先于
    自动加载的脚本

## Interpolation

motion-interpolation-type = 类型：
motion-interpolation-label = 插值：
motion-interpolation-linear = 线性
motion-interpolation-pchip = Pchip
motion-interpolation-makima = Makima
motion-interpolation-step = 阶梯
motion-interpolation-smooth-pchip = 平滑（PCHIP）
motion-interpolation-smooth-makima = 平滑（Makima）

## Motion providers

motion-provider = 运动生成器
motion-provider-tooltip = 运动
motion-provider-label = 运动生成器：
motion-provider-custom-curve = 自定义曲线
motion-provider-looping-script = 循环脚本
motion-provider-pattern = 模式
motion-provider-random = 随机
motion-provider-common-settings = 通用设置
motion-provider-advanced-settings = 高级设置
motion-provider-input-axis = 输入轴
motion-provider-blend = 混合值
motion-provider-blend-help =
    当此轴已加载脚本
    且运动生成器正在运行时，
    输出值将按下方滑块
    混合两者
motion-provider-blend-script = 脚本 { $percent }
motion-provider-blend-provider = 生成器 { $percent }
motion-provider-blend-script-classic = 脚本：{ $percent }
motion-provider-blend-provider-classic = 生成器：{ $percent }
motion-provider-gaps = 空隙
motion-provider-fill-script-gaps = 填充脚本空隙
motion-provider-minimum-gap = 最短空隙
motion-provider-gap-fill = 空隙填充
motion-provider-fill-at-least = 填充至少
motion-provider-script-gaps = 的 { $axis } 脚本空隙
motion-provider-match-axis-speed = 匹配 { $axis } 速度
motion-provider-match-speed = 匹配速度
motion-provider-update-when = 更新条件
motion-provider-update-when-classic = 更新条件…
motion-provider-media-paused = 媒体已暂停
motion-provider-axis-without-script = { $axis } 没有脚本
motion-provider-axis-has-no-script = { $axis } 轴没有脚本
motion-provider-without-script = 轴没有脚本
motion-provider-axis-moves = 轴移动时
motion-provider-is-moving = 正在移动
motion-provider-range = 运动生成器范围
motion-range-label = 范围：
motion-range-values = { $lower }–{ $upper } %
motion-pattern-label = 模式：
motion-pattern-triangle = 三角波
motion-pattern-sine = 正弦波
motion-pattern-double-bounce = 双重弹跳
motion-pattern-sharp-bounce = 急速弹跳
motion-pattern-saw = 锯齿波
motion-pattern-square = 方波

## Custom curve

motion-curve-restart = 重新开始曲线播放
motion-curve-reset = 重置曲线播放
motion-curve-loop = 循环
motion-curve-loop-label = 循环：
motion-curve-sync-on-end = 结束时同步
motion-curve-sync-on-end-label = 结束时同步：
motion-curve-point = { $time } 秒，{ $value }

## Looping script

motion-looping-script = 脚本
motion-looping-script-label = 脚本：
motion-looping-load = 加载脚本
motion-looping-load-accessible = 加载循环脚本
motion-looping-picker-failed = 无法打开脚本选择器：{ $error }
motion-looping-no-axes = 该 Funscript 不包含此设备的轴
motion-looping-no-keyframes = 该 Funscript 不包含关键帧
motion-looping-load-failed = 无法加载运动脚本 { $path }：{ $error }

## Smart limit

motion-smart-limit-input-axis = 输入轴：
motion-smart-limit-mode = 模式：
motion-smart-limit-mode-value = 值
motion-smart-limit-mode-speed = 速度
motion-smart-limit-choose-input = 选择一个输入轴，用另一个轴限制此轴。
motion-smart-limit-when = 当…
motion-smart-limit-then = 则…
motion-smart-limit-from-target = （相对目标值）
motion-smart-limit-plot-input = 输入
motion-smart-limit-when-axis = 轴值为 { $value }
motion-smart-limit-when-input = { $axis } 轴值为：{ $value }
motion-smart-limit-range = 将 { $axis } 轴范围限制为：±{ $value }
motion-smart-limit-speed = 将 { $axis } 轴速度限制为：{ $value }
motion-smart-limit-point = { $input }，{ $output }

## Sync settings

motion-sync-settings = 同步设置
motion-sync-settings-title = 同步设置
motion-sync-duration = 时长：
motion-sync-duration-accessible = 同步时长
motion-sync-duration-value = { $seconds } 秒
motion-sync-ignored-reasons = 忽略的同步原因：
motion-sync-warning = 同步会平滑变化，防止突然运动。仅在必要时更改忽略的原因。
motion-sync-reason-placeholder = 自定义原因
motion-sync-custom-reason = 自定义同步原因
motion-sync-add-reason = 添加原因
motion-sync-remove-reason = 移除原因
motion-sync-choose-reason = 选择原因
motion-sync-clipboard = 剪贴板
motion-sync-copy-reasons = 复制原因
motion-sync-paste-reasons = 粘贴原因
motion-sync-move-reason-up = 上移原因
motion-sync-move-reason-down = 下移原因
