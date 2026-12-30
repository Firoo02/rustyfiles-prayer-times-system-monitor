//! System Monitor glass panel above the right island: detailed live bars for CPU, GPU (with temperature & VRAM when available),
//! and RAM, plus a button to open Windows Task Manager.

use std::time::Instant;

use gpui::*;
use rf_ui::{FluentBuilder as _, Icon, IconName as L, h_flex, tokens::icon, v_flex};
use rf_win::dock::panel::{self as geo, CloseCause};

use super::panel_parts::Look;
use super::sysmon::{self, SysMonState};
use crate::glass_watch::{self, PopupGlass};
use crate::rtl::display_text;

pub const WIDTH: f32 = 316.0;
const PAD: f32 = 12.0;
const HEADER_H: f32 = 28.0;
const CARD_H: f32 = 58.0;
const CARD_GAP: f32 = 8.0;
const FOOTER_H: f32 = 34.0;

pub fn size_for(has_gpu: bool) -> (f32, f32) {
    let cards = if has_gpu { 3.0 } else { 2.0 };
    let h = 2.0 * PAD + HEADER_H + 8.0 + cards * CARD_H + (cards - 1.0) * CARD_GAP + 10.0 + FOOTER_H;
    (WIDTH, h)
}

pub struct SysMonView {
    hwnd: isize,
    popup: Option<PopupGlass>,
    _watch: Option<Task<()>>,
    shown: bool,
    closing: bool,
    anim: Option<(Instant, bool)>,
    focus: FocusHandle,
    reported: (f32, f32),
    _obs: Subscription,
}

impl SysMonView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        if !cx.has_global::<SysMonState>() {
            cx.set_global(SysMonState::default());
        }
        let obs = cx.observe_global::<SysMonState>(|this: &mut Self, cx| {
            if this.shown {
                this.refit(cx);
                cx.notify();
            }
        });
        let has_gpu = sysmon::snapshot(cx).is_some_and(|s| s.gpu_pct.is_some());
        SysMonView {
            hwnd: crate::look::window::hwnd_of(window),
            popup: None,
            _watch: None,
            shown: false,
            closing: false,
            anim: None,
            focus: cx.focus_handle(),
            reported: size_for(has_gpu),
            _obs: obs,
        }
    }

    pub fn size(&self, cx: &App) -> (f32, f32) {
        let has_gpu = sysmon::snapshot(cx).is_some_and(|s| s.gpu_pct.is_some());
        size_for(has_gpu)
    }

    fn live(&self) -> bool {
        self.shown && !self.closing
    }

    fn refit(&mut self, cx: &mut Context<Self>) {
        let size = self.size(cx);
        if size != self.reported {
            self.reported = size;
            super::panel::relayout_sized(super::panel::SYSMON, size, cx);
        }
    }

    pub fn on_open(&mut self, _dark: bool, _window: &mut Window, cx: &mut Context<Self>) {
        self.shown = true;
        self.closing = false;
        self.anim = Some((Instant::now(), true));
        self.reported = self.size(cx);
        cx.notify();
    }

    pub fn on_reopen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = true;
        self.closing = false;
        self.anim = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub fn on_shown(&mut self, dark: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.popup.is_none() && self.shown {
            self.popup = Some(match super::grow_host::shape_for_attach(super::panel::SYSMON, cx) {
                Some((shape, radius)) => PopupGlass::start_dock_panel_shaped(self.hwnd, dark, shape, radius),
                None => PopupGlass::start_dock_panel(self.hwnd, dark),
            });
            self._watch = Some(glass_watch::watch(cx, |this: &mut Self| this.popup.as_mut()));
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub fn on_close(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.closing = true;
        self.anim = Some((Instant::now(), false));
        cx.notify();
    }

    pub fn on_hidden(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.shown = false;
        self.closing = false;
        self.anim = None;
        self.popup = None;
        self._watch = None;
        cx.notify();
    }
}

impl Render for SysMonView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.shown {
            return div().size_full().into_any_element();
        }
        window.keep_left_to_right(true);
        let pal = super::panel::palette(cx);
        let look = Look::of(pal);
        let grown = super::grow_host::view_frame(super::panel::SYSMON, window, cx);
        let fill = glass_watch::dock_panel_fill(look.dark, grown.map_or_else(|| self.popup.as_ref().is_none_or(|g| g.fallback()), |g| g.plain));
        let frame = match (self.anim, grown) {
            (_, Some(_)) | (None, None) => geo::Frame { opacity: 1.0, drop_px: 0.0, done: true },
            (Some((t, opening)), None) => geo::frame(t.elapsed().as_millis() as u32, opening, crate::settings::animations()),
        };
        if !frame.done || grown.is_some_and(|g| g.moving) {
            window.request_animation_frame();
        }

        let snap = sysmon::snapshot(cx);
        let accent_rgb = cx.try_global::<super::look::Env>().map_or(0x0078D4, |e| e.accent);
        let (text, secondary) = (look.pal.text().hsla(), look.pal.text_secondary().hsla());
        let (hover, pressed, field) = (look.pal.hover_fill().hsla(), look.pal.press_plate().hsla(), look.pal.field_fill().hsla());
        let track_bg = look.pal.separator().hsla();
        let dark = look.dark;

        let metric_card = |ic: L, title: String, subtitle: String, pct: u8| {
            let pct_color = sysmon::load_color(pct, look.pal);
            let bar = sysmon::bar_color(pct, accent_rgb, dark);
            let width_pct = (f32::from(pct) / 100.0).clamp(0.0, 1.0);
            v_flex()
                .h(px(CARD_H))
                .px(px(10.))
                .py(px(8.))
                .gap(px(6.))
                .rounded(px(10.))
                .bg(field)
                .justify_center()
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(8.))
                                .min_w_0()
                                .flex_1()
                                .child(Icon::new(ic).size(icon::MD).text_color(bar))
                                .child(
                                    v_flex()
                                        .min_w_0()
                                        .flex_1()
                                        .child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).truncate().child(title))
                                        .child(div().text_size(px(11.)).text_color(secondary).truncate().child(subtitle)),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(15.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(pct_color)
                                .child(format!("{pct}%")),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(5.))
                        .rounded_full()
                        .bg(track_bg)
                        .overflow_hidden()
                        .child(div().h_full().w(relative(width_pct)).rounded_full().bg(bar)),
                )
        };

        let mut cards = v_flex().gap(px(CARD_GAP));
        if let Some(s) = snap {
            cards = cards.child(metric_card(
                L::Cpu,
                "CPU".to_string(),
                display_text(&format!("{} أنوية منطقية", s.cpu_cores)),
                s.cpu_pct,
            ));
            if let Some(gpu) = s.gpu_pct {
                let mut parts = Vec::new();
                if let Some(name) = &s.gpu_name {
                    parts.push(name.replace("NVIDIA GeForce ", ""));
                }
                if let Some(t) = s.gpu_temp_c {
                    parts.push(format!("{t}°C"));
                }
                if let (Some(u), Some(tot)) = (s.gpu_vram_used_gb, s.gpu_vram_total_gb) {
                    parts.push(format!("{u:.1}/{tot:.1} GB"));
                }
                let sub = if parts.is_empty() { "GPU 3D".to_string() } else { parts.join(" • ") };
                cards = cards.child(metric_card(L::Monitor, "GPU".to_string(), sub, gpu));
            }
            cards = cards.child(metric_card(
                L::Gauge,
                "RAM".to_string(),
                format!("{:.1} / {:.1} GB", s.ram_used_gb, s.ram_total_gb),
                s.ram_pct,
            ));
        } else {
            cards = cards.child(div().h(px(CARD_H)).flex().items_center().justify_center().text_color(secondary).child(display_text("جاري القراءة…")));
        }

        let header = h_flex()
            .h(px(HEADER_H))
            .items_center()
            .justify_between()
            .child(
                h_flex()
                    .items_center()
                    .gap(px(8.))
                    .child(Icon::new(L::Activity).size(icon::MD).text_color(rgb(accent_rgb)))
                    .child(div().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).child(display_text("استخدام الجهاز"))),
            )
            .child(div().text_size(px(11.)).text_color(secondary).child("Live"));

        let footer = h_flex()
            .id("sysmon-open-taskmgr")
            .h(px(FOOTER_H))
            .px(px(12.))
            .gap(px(8.))
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .bg(field)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(pressed))
            .child(Icon::new(L::ExternalLink).size(icon::SM).text_color(secondary))
            .child(div().text_size(px(12.5)).font_weight(FontWeight::MEDIUM).child(display_text("فتح مدير المهام (Task Manager)")))
            .on_click(|_, _, cx| {
                super::actions::open_task_manager();
                super::panel::close(CloseCause::Chosen, cx);
            });

        let body = v_flex()
            .size_full()
            .p(px(PAD))
            .opacity(frame.opacity)
            .mt(px(frame.drop_px))
            .child(header)
            .child(div().h(px(8.)))
            .child(cards)
            .child(div().h(px(10.)))
            .child(footer);

        let font = super::host::dock_font(cx);
        div()
            .id("sysmon-panel")
            .relative()
            .size_full()
            .when_some(font, |d, f| d.font_family(f))
            .when(grown.is_none(), |d| d.bg(fill))
            .children(grown.map(|g| super::grow_view::wash(&g, fill)))
            .children(grown.and_then(|g| super::grow_view::hairline(&g, look.pal)))
            .text_color(text)
            .text_size(px(13.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if this.live() && ev.keystroke.key == "escape" {
                    cx.stop_propagation();
                    cx.defer(|cx| super::panel::close(CloseCause::Escape, cx));
                }
            }))
            .child(match grown {
                Some(g) => super::grow_view::body(&g, body).into_any_element(),
                None => body.into_any_element(),
            })
            .into_any_element()
    }
}
