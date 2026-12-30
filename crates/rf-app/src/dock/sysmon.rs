//! Live CPU, GPU and RAM readout beside the right island's clock (`dock_sysmon`, on by default).
//! The numbers are sampled on a worker thread by `rf_win::sysstatus::sysmon::Sampler` and stored in [`SysMonState`] so both the right
//! island and the expanded System Monitor panel share the exact same live snapshot.

use gpui::{AnyElement, App, FontFeatureTag, FontFeatures, FontWeight, GlobalContext as _, Hsla, IntoElement as _, ParentElement as _, Styled as _, div, px, rgb};
use rf_ui::{h_flex, v_flex};
use rf_win::sysstatus::sysmon::Snapshot;

use super::look::Palette;

/// Latest system resource snapshot shared between `RightIsland` and `SysMonView`.
#[derive(Default)]
pub struct SysMonState {
    pub snapshot: Option<Snapshot>,
}

impl gpui::Global for SysMonState {}

pub fn snapshot(cx: &App) -> Option<Snapshot> {
    cx.try_global::<SysMonState>().and_then(|s| s.snapshot.clone())
}

/// Updates the global snapshot. Returns true when it changed.
pub fn set_snapshot(snap: Option<Snapshot>, cx: &mut App) -> bool {
    if !cx.has_global::<SysMonState>() {
        cx.set_global(SysMonState::default());
    }
    if cx.global::<SysMonState>().snapshot == snap {
        return false;
    }
    cx.update_global::<SysMonState, _>(|s, _| s.snapshot = snap);
    true
}

/// Whether the setting is on (defaults to true when settings are unavailable).
pub fn on(cx: &App) -> bool {
    cx.try_global::<crate::settings::Settings>().is_none_or(|s| s.dock_sysmon)
}

/// Dock units for one metric column (e.g. `CPU` / `100%`) and the padding/gaps around the block.
pub const COL_W: f32 = 34.0;
pub const COL_GAP: f32 = 4.0;
pub const PAD_X: f32 = 7.0;
pub const BLOCK_H: f32 = 36.0;

/// Fixed width of the CPU / GPU / RAM widget in dock units so numbers never jitter the island width.
pub fn widget_width(has_gpu: bool) -> f32 {
    let cols = if has_gpu { 3.0 } else { 2.0 };
    let gaps = if has_gpu { 2.0 } else { 1.0 };
    2.0 * PAD_X + cols * COL_W + gaps * COL_GAP
}

/// Semantic load color: normal text under 70%, warm amber 70–89%, soft red-coral at 90%+.
pub fn load_color(pct: u8, pal: Palette) -> Hsla {
    let dark = pal.mix < 0.5;
    if pct >= 90 {
        rgb(if dark { 0xF87171 } else { 0xDC2626 }).into()
    } else if pct >= 70 {
        rgb(if dark { 0xFBBF24 } else { 0xD97706 }).into()
    } else {
        pal.text().hsla()
    }
}

/// Bar fill color tuned for dark and light glass panels.
pub fn bar_color(pct: u8, accent_rgb: u32, dark: bool) -> Hsla {
    if pct >= 90 {
        rgb(if dark { 0xF87171 } else { 0xDC2626 }).into()
    } else if pct >= 75 {
        rgb(if dark { 0xFBBF24 } else { 0xD97706 }).into()
    } else {
        rgb(accent_rgb).into()
    }
}

fn tabular_features() -> FontFeatures {
    FontFeatures::new([(FontFeatureTag::expect_valid(*b"tnum"), 1)])
}

/// Compact 2-line tabular readout for the Right Island (`CPU`, `GPU`, `RAM`).
pub fn block(snap: &Snapshot, pal: Palette, k: f32) -> AnyElement {
    let secondary = pal.text_secondary().hsla();
    let col = |label: &'static str, pct: u8| {
        v_flex()
            .w(px(COL_W * k))
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .child(
                div()
                    .whitespace_nowrap()
                    .text_size(px(9.5 * k))
                    .line_height(px(12.0 * k))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(secondary)
                    .child(label),
            )
            .child(
                div()
                    .whitespace_nowrap()
                    .text_size(px(12.0 * k))
                    .line_height(px(15.0 * k))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(load_color(pct, pal))
                    .child(format!("{pct}%")),
            )
    };

    let mut row = h_flex()
        .h(px(BLOCK_H * k))
        .px(px(PAD_X * k))
        .gap(px(COL_GAP * k))
        .items_center()
        .justify_center()
        .font_features(tabular_features())
        .child(col("CPU", snap.cpu_pct));

    if let Some(gpu) = snap.gpu_pct {
        row = row.child(col("GPU", gpu));
    }

    row.child(col("RAM", snap.ram_pct)).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::widget_width;

    #[test]
    fn width_scales_cleanly_for_two_or_three_columns() {
        assert!(widget_width(true) > widget_width(false));
        assert_eq!(widget_width(true), 124.0);
        assert_eq!(widget_width(false), 86.0);
    }
}
