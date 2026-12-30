//! The System Monitor panel as a slot of `panel.rs`: placed above the right island using the exact same glass, animation,
//! and closing machinery as `eject_panel.rs`.

use std::rc::Rc;

use gpui::*;

use super::{Hooks, PanelId, Side, Slot, host, host_global, open_hidden, panel};
use crate::dock::host::Kind;
use crate::dock::sysmon_view::SysMonView;

pub const SYSMON: PanelId = PanelId("sysmon");

struct SysMonHooks {
    handle: WindowHandle<SysMonView>,
    view: Entity<SysMonView>,
}

impl Hooks for SysMonHooks {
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
    fn size(&self, cx: &App) -> (f32, f32) {
        self.view.read(cx).size(cx)
    }
    fn remove(&self, cx: &mut App) {
        let _ = self.handle.update(cx, |v, window, cx| {
            v.on_hidden(window, cx);
            window.remove_window();
        });
    }
}

pub(super) fn create(cx: &mut App) -> bool {
    if panel(cx).is_some_and(|p| p.slot(SYSMON).is_some()) {
        return true;
    }
    let Some((scale, _)) = host::monitor_work(cx) else { return false };
    let Some(near) = host::visible_glass_rect(Kind::Right, cx) else { return false };
    let Some(island) = panel(cx).and_then(|p| p.right_island.clone()) else { return false };
    let display = cx.primary_display().map(|d| d.id());
    let has_gpu = crate::dock::sysmon::snapshot(cx).is_some_and(|s| s.gpu_pct.is_some());
    let size = crate::dock::sysmon_view::size_for(has_gpu);
    let Some(handle) = open_hidden(size, display, near, scale, SysMonView::new, cx) else { return false };
    let Ok(view) = handle.entity(cx) else { return false };
    let hwnd = handle.update(cx, |_, window, _| crate::look::window::hwnd_of(window)).unwrap_or(0);
    if hwnd == 0 {
        return false;
    }
    let window = handle.window_id();
    host_global(cx).slots.push(Slot { id: SYSMON, kind: Kind::Right, side: Side::Right, hwnd, window, island, hooks: Rc::new(SysMonHooks { handle, view }) });
    true
}

pub fn toggle_sysmon(cx: &mut App) {
    super::more::toggle_made(SYSMON, crate::dock::host::MonId::HOME, cx);
}
