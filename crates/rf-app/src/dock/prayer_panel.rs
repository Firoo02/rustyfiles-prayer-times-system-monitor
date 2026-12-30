//! The Prayer Times panel as a slot of `panel.rs`: placed above the left island using RustyFiles' native glass panel machinery.

use std::rc::Rc;

use gpui::*;

use super::{Hooks, PanelId, Side, Slot, host, host_global, open_hidden, panel};
use crate::dock::host::Kind;
use crate::dock::prayer_view::PrayerView;

pub const PRAYER: PanelId = PanelId("prayer");

struct PrayerHooks {
    handle: WindowHandle<PrayerView>,
}

impl Hooks for PrayerHooks {
    fn on_open(&self, dark: bool, cx: &mut App) {
        let _ = self.handle.update(cx, |v, window, cx| v.on_open(dark, window, cx));
    }
    fn on_reopen(&self, _dark: bool, cx: &mut App) {
        let _ = self.handle.update(cx, |v, window, cx| v.on_reopen(window, cx));
    }
    fn redraw(&self, cx: &mut App) {
        let _ = self.handle.update(cx, |_, window, _| window.refresh());
    }
    fn on_shown(&self, dark: bool, cx: &mut App) {
        let _ = self.handle.update(cx, |v, window, cx| v.on_shown(dark, window, cx));
    }
    fn on_close(&self, cx: &mut App) {
        let _ = self.handle.update(cx, |v, window, cx| v.on_close(window, cx));
    }
    fn on_hidden(&self, cx: &mut App) {
        let _ = self.handle.update(cx, |v, window, cx| v.on_hidden(window, cx));
    }
    fn size(&self, _cx: &App) -> (f32, f32) {
        crate::dock::prayer_view::size()
    }
    fn remove(&self, cx: &mut App) {
        let _ = self.handle.update(cx, |v, window, cx| {
            v.on_hidden(window, cx);
            window.remove_window();
        });
    }
}

pub(super) fn create(cx: &mut App) -> bool {
    if panel(cx).is_some_and(|p| p.slot(PRAYER).is_some()) {
        return true;
    }
    let Some((scale, _)) = host::monitor_work(cx) else { return false };
    let Some(near) = host::start_anchor(cx).or_else(|| host::visible_glass_rect(Kind::Left, cx)) else { return false };
    let Some(island) = host::island_glass(host::leading_kind(cx), cx).or_else(|| panel(cx).and_then(|p| p.left_island.clone())) else { return false };
    let display = cx.primary_display().map(|d| d.id());
    let size = crate::dock::prayer_view::size();
    let Some(handle) = open_hidden(size, display, near, scale, PrayerView::new, cx) else { return false };
    let hwnd = handle.update(cx, |_, window, _| crate::look::window::hwnd_of(window)).unwrap_or(0);
    if hwnd == 0 {
        return false;
    }
    let window = handle.window_id();
    host_global(cx).slots.push(Slot { id: PRAYER, kind: Kind::Left, side: Side::Left, hwnd, window, island, hooks: Rc::new(PrayerHooks { handle }) });
    true
}

pub fn toggle_prayer(cx: &mut App) {
    super::more::toggle_made(PRAYER, crate::dock::host::MonId::HOME, cx);
}
