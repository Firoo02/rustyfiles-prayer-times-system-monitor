//! Prayer Times glass panel above the left island: shows the active prayer, a large live HH:MM:SS countdown with progress bar
//! toward the next prayer, and today's full schedule (Fajr, Sunrise, Dhuhr, Asr, Maghrib, Isha).

use std::time::Instant;

use gpui::*;
use rf_ui::{FluentBuilder as _, Icon, IconName as L, h_flex, tokens::icon, v_flex};
use rf_win::dock::panel::{self as geo, CloseCause};

use super::panel_parts::Look;
use super::prayer::{self, Prayer, PrayerState};
use crate::glass_watch::{self, PopupGlass};
use crate::rtl::display_text;

pub const WIDTH: f32 = 326.0;
pub const HEIGHT: f32 = 376.0;
const PAD: f32 = 12.0;

pub fn size() -> (f32, f32) {
    (WIDTH, HEIGHT)
}

pub struct PrayerView {
    hwnd: isize,
    popup: Option<PopupGlass>,
    _watch: Option<Task<()>>,
    shown: bool,
    closing: bool,
    anim: Option<(Instant, bool)>,
    focus: FocusHandle,
    _obs: Subscription,
}

impl PrayerView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        if !cx.has_global::<PrayerState>() {
            cx.set_global(PrayerState::default());
        }
        let obs = cx.observe_global::<PrayerState>(|this: &mut Self, cx| {
            if this.shown {
                cx.notify();
            }
        });
        PrayerView {
            hwnd: crate::look::window::hwnd_of(window),
            popup: None,
            _watch: None,
            shown: false,
            closing: false,
            anim: None,
            focus: cx.focus_handle(),
            _obs: obs,
        }
    }

    fn live(&self) -> bool {
        self.shown && !self.closing
    }

    pub fn on_open(&mut self, _dark: bool, _window: &mut Window, cx: &mut Context<Self>) {
        self.shown = true;
        self.closing = false;
        self.anim = Some((Instant::now(), true));
        prayer::set_status(Some(prayer::current_status(cx)), cx);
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
            self.popup = Some(match super::grow_host::shape_for_attach(super::panel::PRAYER, cx) {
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

impl Render for PrayerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.shown {
            return div().size_full().into_any_element();
        }
        window.keep_left_to_right(true);
        let pal = super::panel::palette(cx);
        let look = Look::of(pal);
        let grown = super::grow_host::view_frame(super::panel::PRAYER, window, cx);
        let fill = glass_watch::dock_panel_fill(look.dark, grown.map_or_else(|| self.popup.as_ref().is_none_or(|g| g.fallback()), |g| g.plain));
        let frame = match (self.anim, grown) {
            (_, Some(_)) | (None, None) => geo::Frame { opacity: 1.0, drop_px: 0.0, done: true },
            (Some((t, opening)), None) => geo::frame(t.elapsed().as_millis() as u32, opening, crate::settings::animations()),
        };
        if !frame.done || grown.is_some_and(|g| g.moving) {
            window.request_animation_frame();
        }

        let status = prayer::cached(cx).unwrap_or_else(|| prayer::current_status(cx));
        let accent_rgb = cx.try_global::<super::look::Env>().map_or(0x0078D4, |e| e.accent);
        let accent: Hsla = rgb(accent_rgb).into();
        let (text, secondary) = (look.pal.text().hsla(), look.pal.text_secondary().hsla());
        let field = look.pal.field_fill().hsla();
        let track_bg = look.pal.separator().hsla();
        let dark = look.dark;
        let active_icon_color = status.current.icon_color(dark);

        let header = h_flex()
            .h(px(28.))
            .items_center()
            .justify_between()
            .child(
                div()
                    .px(px(8.))
                    .py(px(3.))
                    .rounded_full()
                    .bg(field)
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(active_icon_color)
                    .child(status.current_line()),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(display_text(&format!("مواقيت الصلاة — {}", status.city))),
                    )
                    .child(Icon::new(status.current.icon()).size(icon::MD).text_color(active_icon_color)),
            );

        let hero = v_flex()
            .px(px(12.))
            .py(px(10.))
            .gap(px(6.))
            .rounded(px(10.))
            .bg(field)
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(22.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(accent)
                            .font_features(FontFeatures::new([(FontFeatureTag::expect_valid(*b"tnum"), 1)]))
                            .child(prayer::format_hms(status.remaining_secs)),
                    )
                    .child(
                        v_flex()
                            .items_end()
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(display_text(&format!("القادمة: {}", status.next.ar_name()))),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(secondary)
                                    .child(status.remaining_words()),
                            ),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(5.))
                    .rounded_full()
                    .bg(track_bg)
                    .overflow_hidden()
                    .child(div().h_full().w(relative(status.progress)).rounded_full().bg(accent)),
            );

        let rows_data: [(&'static str, L, i64, Option<Prayer>); 6] = [
            ("الفجر", L::SunMoon, status.today.fajr, Some(Prayer::Fajr)),
            ("الشروق", L::Sun, status.today.sunrise, None),
            ("الظهر", L::Sun, status.today.dhuhr, Some(Prayer::Dhuhr)),
            ("العصر", L::CloudSun, status.today.asr, Some(Prayer::Asr)),
            ("المغرب", L::Sunset, status.today.maghrib, Some(Prayer::Maghrib)),
            ("العشاء", L::Moon, status.today.isha, Some(Prayer::Isha)),
        ];

        let mut list = v_flex().gap(px(4.));
        for (name, ic, at_ms, prayer_opt) in rows_data {
            let is_current = prayer_opt == Some(status.current);
            let is_next = prayer_opt == Some(status.next);
            let badge: Option<(&'static str, Hsla)> = if is_current {
                Some(("الآن", active_icon_color))
            } else if is_next {
                Some(("القادمة", accent))
            } else {
                None
            };
            let ic_color = prayer_opt.map_or(secondary, |p| if is_current || is_next { p.icon_color(dark) } else { secondary });
            list = list.child(
                h_flex()
                    .h(px(34.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .when(is_current || is_next, |d| d.bg(field))
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(if is_current || is_next { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                                    .text_color(if is_current || is_next { text } else { secondary })
                                    .child(prayer::format_clock_12h(at_ms)),
                            )
                            .when_some(badge, |d, (tag, col)| {
                                d.child(
                                    div()
                                        .px(px(6.))
                                        .py(px(1.))
                                        .rounded_full()
                                        .bg(track_bg)
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(col)
                                        .child(display_text(tag)),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(if is_current || is_next { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                                    .text_color(if is_current || is_next { text } else { secondary })
                                    .child(display_text(name)),
                            )
                            .child(Icon::new(ic).size(icon::SM).text_color(ic_color)),
                    ),
            );
        }

        let body = v_flex()
            .size_full()
            .p(px(PAD))
            .opacity(frame.opacity)
            .mt(px(frame.drop_px))
            .child(header)
            .child(div().h(px(8.)))
            .child(hero)
            .child(div().h(px(8.)))
            .child(list);

        let font = super::host::dock_font(cx);
        div()
            .id("prayer-panel")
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
