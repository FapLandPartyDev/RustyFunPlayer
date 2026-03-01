# AxisValues rendering addendum: requested icon size is overridden

**Concrete source-level FAIL:** the current Button.icon composition does not retain the requested24px AxisValues chevron. This is separate from, and does not invalidate, the percentage function's147,275-case numeric PASS in the frozen implementation review. No production edits or native pixel pass are claimed.

The checked dependency is exactly gpui-component0.10.0. Its copied sources/hashes are retained here. Production values.rs d31147c5ec0b7c3e1ae880d69e60f7df9d902badbb9f46c07819b0d0d9f13fe9 constructs a default Button with explicit36×36 styled hitbox and `.icon(Icon::default().path(...).size(px(24.0)))`.

The actual renderer chain:

1. Button defaults `size: Size::Medium` (button/button.rs~274). Setting `.w/.h` modifies its StyleRefinement, not this field.
2. Button::render computes `icon_size` from that size (~647) and invokes `ButtonIcon.with_size(icon_size)` (~806).
3. ButtonIcon::render invokes its enclosed Icon.with_size(self.size) (~120), even for a supplied Icon with explicit styled dimensions.
4. Icon.with_size assigns `self.size=Some(Medium)` (icon.rs~254). Icon.into_svg first copies the explicit style, then applies this size (~225), overwriting width/height with `size_4()`.
5. `size_4` is one rem. Root::render sets the window rem size from theme.font_size (root.rs~725); main.rs sets that font size to13px. The resulting icon size is therefore **13×13px**, not24×24.

The initial message called the default Medium16px; that assumed the default rem size. Checking Root's rem assignment corrected the conclusion to one rem/current13px. No native measured pixel size was asserted.

This affects other baseline toolbar icons using the same Button.icon pattern, not just values. An explicit36px button target does not fix the inner glyph. The former current captures' small glyph appearance is consistent with this chain but is not used as a precise runtime size measurement here.

A suitable correction is an explicit-size Icon rendered as a raw Button child (which avoids ButtonIcon's automatic Sizable override), or a dedicated toolbar-button helper whose icon sizing is controlled directly. Preserve hover/focus/loading/click/tooltip behavior and verify the resolved icon bounds. Do not silently patch the third-party package or tune rem size globally to compensate: that changes unrelated text/control metrics. The original header's24px wide/36px high PackIcon uses a24×24 Canvas in a centered uniform Viewbox, so a correctly centered24px square glyph in the36px target is the relevant geometry.

Re-check the corrected source and native GPUI glyph bounds, then compare against original WPF at96DPI. Exact SVG path provenance alone is insufficient to pass rendering. Native WPF bar, typography/small caps, layout rounding, theme configuration and full view/product gates remain open/FAIL.
