//! Offline astronomical prayer-times engine (Egyptian General Authority of Survey angles: Fajr 19.5°, Isha 17.5°, Shafi'i Asr)
//! and compact Left-Island dock block showing the active prayer and a live HH:MM:SS countdown to the next prayer.

use chrono::{DateTime, Days, Local, NaiveDate, TimeZone, Timelike, Utc};
use gpui::{AnyElement, App, FontFeatureTag, FontFeatures, FontWeight, GlobalContext as _, Hsla, IntoElement as _, ParentElement as _, Styled as _, div, px, rgb};
use rf_ui::{Icon, IconName as L, h_flex, v_flex};

use super::look::Palette;
use crate::rtl::display_text;

/// The five daily obligatory prayers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prayer {
    Fajr,
    Dhuhr,
    Asr,
    Maghrib,
    Isha,
}

impl Prayer {
    pub const ALL: [Prayer; 5] = [Prayer::Fajr, Prayer::Dhuhr, Prayer::Asr, Prayer::Maghrib, Prayer::Isha];

    pub fn ar_name(self) -> &'static str {
        match self {
            Prayer::Fajr => "الفجر",
            Prayer::Dhuhr => "الظهر",
            Prayer::Asr => "العصر",
            Prayer::Maghrib => "المغرب",
            Prayer::Isha => "العشاء",
        }
    }

    pub fn icon(self) -> L {
        match self {
            Prayer::Fajr => L::SunMoon,
            Prayer::Dhuhr => L::Sun,
            Prayer::Asr => L::CloudSun,
            Prayer::Maghrib => L::Sunset,
            Prayer::Isha => L::Moon,
        }
    }

    pub fn icon_color(self, dark: bool) -> Hsla {
        let hex = match (self, dark) {
            (Prayer::Fajr, true) => 0x93C5FD,
            (Prayer::Fajr, false) => 0x2563EB,
            (Prayer::Dhuhr, true) => 0xFBBF24,
            (Prayer::Dhuhr, false) => 0xD97706,
            (Prayer::Asr, true) => 0xF59E0B,
            (Prayer::Asr, false) => 0xB45309,
            (Prayer::Maghrib, true) => 0xFB923C,
            (Prayer::Maghrib, false) => 0xEA580C,
            (Prayer::Isha, true) => 0xC4B5FD,
            (Prayer::Isha, false) => 0x6D28D9,
        };
        rgb(hex).into()
    }
}

/// All six daily solar times in UTC milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DayTimes {
    pub fajr: i64,
    pub sunrise: i64,
    pub dhuhr: i64,
    pub asr: i64,
    pub maghrib: i64,
    pub isha: i64,
}

impl DayTimes {
    pub fn of(self, p: Prayer) -> i64 {
        match p {
            Prayer::Fajr => self.fajr,
            Prayer::Dhuhr => self.dhuhr,
            Prayer::Asr => self.asr,
            Prayer::Maghrib => self.maghrib,
            Prayer::Isha => self.isha,
        }
    }
}

/// Complete live prayer status used by both `LeftIsland` and `PrayerView`.
#[derive(Clone, Debug, PartialEq)]
pub struct PrayerStatus {
    pub city: String,
    pub current: Prayer,
    pub next: Prayer,
    pub remaining_secs: u64,
    pub progress: f32,
    pub today: DayTimes,
    pub next_at_ms: i64,
}

impl PrayerStatus {
    pub fn current_line(&self) -> String {
        display_text(&format!("الآن: {}", self.current.ar_name()))
    }

    pub fn countdown_line(&self) -> String {
        display_text(&format!("باقي {} على {}", format_hms(self.remaining_secs), self.next.ar_name()))
    }

    pub fn remaining_words(&self) -> String {
        let total_min = (self.remaining_secs + 59) / 60;
        let h = total_min / 60;
        let m = total_min % 60;
        let s = match (h, m) {
            (0, 0) => "أقل من دقيقة".to_string(),
            (0, m) => format!("باقي {} {}", m, ar_minutes(m)),
            (h, 0) => format!("باقي {} {}", h, ar_hours(h)),
            (h, m) => format!("باقي {} {} و{} {}", h, ar_hours(h), m, ar_minutes(m)),
        };
        display_text(&s)
    }
}

fn ar_hours(n: u64) -> &'static str {
    match n {
        1 => "ساعة",
        2 => "ساعتين",
        3..=10 => "ساعات",
        _ => "ساعة",
    }
}

fn ar_minutes(n: u64) -> &'static str {
    match n {
        1 => "دقيقة",
        2 => "دقيقتين",
        3..=10 => "دقائق",
        _ => "دقيقة",
    }
}

/// Formats seconds as `HH:MM:SS` with zero-padded two-digit components.
pub fn format_hms(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

/// Formats a UTC millisecond timestamp as a 12-hour local Arabic clock string (e.g. `5:18 ص`, `2:46 م`).
pub fn format_clock_12h(utc_ms: i64) -> String {
    let Some(utc) = Utc.timestamp_millis_opt(utc_ms).single() else {
        return "--:--".to_string();
    };
    let local: DateTime<Local> = utc.with_timezone(&Local);
    let h24 = local.hour();
    let m = local.minute();
    let (h12, suffix) = match h24 {
        0 => (12, "ص"),
        1..=11 => (h24, "ص"),
        12 => (12, "م"),
        _ => (h24 - 12, "م"),
    };
    display_text(&format!("{h12}:{m:02} {suffix}"))
}

// ---------------------------------------------------------------- Astronomical calculation (Egyptian General Authority)

fn wrap(x: f64, n: f64) -> f64 {
    ((x % n) + n) % n
}

fn sun(jd: f64) -> (f64, f64) {
    let rad = std::f64::consts::PI / 180.0;
    let d = jd - 2451545.0;
    let g = wrap(357.529 + 0.98560028 * d, 360.0);
    let q = wrap(280.459 + 0.98564736 * d, 360.0);
    let l = q + 1.915 * (g * rad).sin() + 0.02 * (2.0 * g * rad).sin();
    let e = 23.439 - 0.00000036 * d;
    let decl = ((e * rad).sin() * (l * rad).sin()).asin() / rad;
    let ra_h = wrap(((e * rad).cos() * (l * rad).sin()).atan2((l * rad).cos()) / rad / 15.0, 24.0);
    let eqt = wrap(q / 15.0 - ra_h + 12.0, 24.0) - 12.0;
    (decl, eqt)
}

/// Computes Egyptian General Authority prayer times (Fajr 19.5°, Isha 17.5°, Shafi'i Asr) for a calendar date.
pub fn day_times(date: NaiveDate, latitude: f64, longitude: f64) -> DayTimes {
    let rad = std::f64::consts::PI / 180.0;
    let midnight_ms = date.and_hms_opt(0, 0, 0).expect("valid midnight").and_utc().timestamp_millis();
    let base_jd = (midnight_ms as f64) / 86_400_000.0 + 2440587.5;

    let at = |init_hour: f64, angle_deg: Option<f64>, side: f64| -> i64 {
        let mut h = init_hour;
        for _ in 0..3 {
            let (decl, eqt) = sun(base_jd + h / 24.0);
            let noon = 12.0 - eqt - longitude / 15.0;
            if side == 0.0 {
                h = noon;
            } else {
                let a = match angle_deg {
                    Some(deg) => deg,
                    None => -(1.0 / (1.0 + ((latitude - decl).abs() * rad).tan())).atan() / rad,
                };
                let cos_ha = (-(a * rad).sin() - (decl * rad).sin() * (latitude * rad).sin())
                    / ((decl * rad).cos() * (latitude * rad).cos());
                let ha = cos_ha.clamp(-1.0, 1.0).acos() / rad / 15.0;
                h = noon + side * ha;
            }
        }
        let raw_ms = midnight_ms as f64 + h * 3_600_000.0;
        ((raw_ms / 60_000.0).round() as i64) * 60_000
    };

    DayTimes {
        fajr: at(3.0, Some(19.5), -1.0),
        sunrise: at(5.0, Some(0.833), -1.0),
        dhuhr: at(10.0, Some(0.0), 0.0),
        asr: at(13.0, None, 1.0),
        maghrib: at(15.0, Some(0.833), 1.0),
        isha: at(17.0, Some(17.5), 1.0),
    }
}

/// Computes the live prayer status for `now_ms` (UTC milliseconds) and `local_date`.
pub fn status_at(now_ms: i64, local_date: NaiveDate, city: &str, lat: f64, lon: f64) -> PrayerStatus {
    let today = day_times(local_date, lat, lon);
    let (current, next, prev_at_ms, next_at_ms) = if now_ms < today.fajr {
        let yesterday = local_date.checked_sub_days(Days::new(1)).unwrap_or(local_date);
        let y_isha = day_times(yesterday, lat, lon).isha;
        (Prayer::Isha, Prayer::Fajr, y_isha, today.fajr)
    } else if now_ms < today.dhuhr {
        (Prayer::Fajr, Prayer::Dhuhr, today.fajr, today.dhuhr)
    } else if now_ms < today.asr {
        (Prayer::Dhuhr, Prayer::Asr, today.dhuhr, today.asr)
    } else if now_ms < today.maghrib {
        (Prayer::Asr, Prayer::Maghrib, today.asr, today.maghrib)
    } else if now_ms < today.isha {
        (Prayer::Maghrib, Prayer::Isha, today.maghrib, today.isha)
    } else {
        let tomorrow = local_date.checked_add_days(Days::new(1)).unwrap_or(local_date);
        let t_fajr = day_times(tomorrow, lat, lon).fajr;
        (Prayer::Isha, Prayer::Fajr, today.isha, t_fajr)
    };

    let remaining_ms = (next_at_ms - now_ms).max(0);
    let remaining_secs = ((remaining_ms + 999) / 1000) as u64;
    let span = (next_at_ms - prev_at_ms).max(1) as f64;
    let elapsed = (now_ms - prev_at_ms).max(0) as f64;
    let progress = (elapsed / span).clamp(0.0, 1.0) as f32;

    PrayerStatus {
        city: city.to_string(),
        current,
        next,
        remaining_secs,
        progress,
        today,
        next_at_ms,
    }
}

/// Computes the live prayer status for the current system clock and settings.
pub fn current_status(cx: &App) -> PrayerStatus {
    let (city, lat, lon) = cx
        .try_global::<crate::settings::Settings>()
        .map(|s| {
            let c = s.dock_prayer_city.trim();
            (
                if c.is_empty() { "القاهرة".to_string() } else { c.to_string() },
                if s.dock_prayer_lat.is_finite() && s.dock_prayer_lat.abs() <= 60.0 { s.dock_prayer_lat } else { 30.0444 },
                if s.dock_prayer_lon.is_finite() && s.dock_prayer_lon.abs() <= 180.0 { s.dock_prayer_lon } else { 31.2357 },
            )
        })
        .unwrap_or_else(|| ("القاهرة".to_string(), 30.0444, 31.2357));
    let now = Local::now();
    status_at(now.timestamp_millis(), now.date_naive(), &city, lat, lon)
}

/// Whether the dock prayer widget is enabled (defaults to true).
pub fn on(cx: &App) -> bool {
    cx.try_global::<crate::settings::Settings>().is_none_or(|s| s.dock_prayer_times)
}

// ---------------------------------------------------------------- Shared global state for LeftIsland + PrayerView

#[derive(Default)]
pub struct PrayerState {
    pub status: Option<PrayerStatus>,
}

impl gpui::Global for PrayerState {}

pub fn cached(cx: &App) -> Option<PrayerStatus> {
    cx.try_global::<PrayerState>().and_then(|s| s.status.clone())
}

pub fn set_status(status: Option<PrayerStatus>, cx: &mut App) {
    if !cx.has_global::<PrayerState>() {
        cx.set_global(PrayerState::default());
    }
    if cx.global::<PrayerState>().status != status {
        cx.update_global::<PrayerState, _>(|s, _| s.status = status);
    }
}

// ---------------------------------------------------------------- Compact Left Island Dock UI

pub const BLOCK_W: f32 = 166.0;
pub const BLOCK_H: f32 = 36.0;
pub const SEP_GAP: f32 = 8.0;

/// Total extra horizontal dock units added to the Left Island when Prayer Times are shown.
pub fn extra_width() -> f32 {
    SEP_GAP + rf_win::dock::layout::SEPARATOR_WIDTH + SEP_GAP + BLOCK_W
}

fn tabular_features() -> FontFeatures {
    FontFeatures::new([(FontFeatureTag::expect_valid(*b"tnum"), 1)])
}

/// Compact 2-line Arabic Prayer Times pill for the Left Island (`الآن: الفجر` / `باقي 05:12:34 على الظهر`).
pub fn block(status: &PrayerStatus, pal: Palette, k: f32) -> AnyElement {
    let dark = pal.mix < 0.5;
    let icon_color = status.current.icon_color(dark);
    let secondary = pal.text_secondary().hsla();

    h_flex()
        .w(px(BLOCK_W * k))
        .h(px(BLOCK_H * k))
        .px(px(7.0 * k))
        .gap(px(7.0 * k))
        .items_center()
        .flex_shrink_0()
        .font_features(tabular_features())
        .child(Icon::new(status.current.icon()).size(px(16.0 * k)).text_color(icon_color))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .items_end()
                .justify_center()
                .child(
                    div()
                        .w_full()
                        .text_right()
                        .whitespace_nowrap()
                        .truncate()
                        .text_size(px(12.0 * k))
                        .line_height(px(15.5 * k))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text().hsla())
                        .child(status.current_line()),
                )
                .child(
                    div()
                        .w_full()
                        .text_right()
                        .whitespace_nowrap()
                        .truncate()
                        .text_size(px(10.5 * k))
                        .line_height(px(13.5 * k))
                        .text_color(secondary)
                        .child(status.countdown_line()),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use super::{Prayer, day_times, format_hms, status_at};

    #[test]
    fn cairo_winter_times_are_ordered_and_accurate() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let t = day_times(date, 30.0444, 31.2357);
        assert!(t.fajr < t.sunrise);
        assert!(t.sunrise < t.dhuhr);
        assert!(t.dhuhr < t.asr);
        assert!(t.asr < t.maghrib);
        assert!(t.maghrib < t.isha);

        // Cairo UTC+2 on Dec 30: Fajr ~05:18 (03:18 UTC), Dhuhr ~11:58 (09:58 UTC), Maghrib ~17:04 (15:04 UTC)
        let mins_utc = |ms: i64| ((ms / 60_000) % 1440 + 1440) % 1440;
        let fajr_m = mins_utc(t.fajr);
        let dhuhr_m = mins_utc(t.dhuhr);
        let maghrib_m = mins_utc(t.maghrib);
        assert!((190..=205).contains(&fajr_m), "fajr UTC min = {fajr_m}");
        assert!((590..=605).contains(&dhuhr_m), "dhuhr UTC min = {dhuhr_m}");
        assert!((895..=915).contains(&maghrib_m), "maghrib UTC min = {maghrib_m}");
    }

    #[test]
    fn status_transitions_across_fajr_and_midnight() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let t = day_times(date, 30.0444, 31.2357);

        // Right after Fajr -> current is Fajr, next is Dhuhr
        let s = status_at(t.fajr + 60_000, date, "القاهرة", 30.0444, 31.2357);
        assert_eq!(s.current, Prayer::Fajr);
        assert_eq!(s.next, Prayer::Dhuhr);
        assert!(s.remaining_secs > 5 * 3600);

        // Before Fajr -> current is Isha, next is Fajr
        let before = status_at(t.fajr - 300_000, date, "القاهرة", 30.0444, 31.2357);
        assert_eq!(before.current, Prayer::Isha);
        assert_eq!(before.next, Prayer::Fajr);
        assert_eq!(before.remaining_secs, 300);

        // After Isha -> current is Isha, next is tomorrow's Fajr
        let after = status_at(t.isha + 600_000, date, "القاهرة", 30.0444, 31.2357);
        assert_eq!(after.current, Prayer::Isha);
        assert_eq!(after.next, Prayer::Fajr);
        assert!(after.remaining_secs > 8 * 3600);
    }

    #[test]
    fn formats_hms_zero_padded() {
        assert_eq!(format_hms(0), "00:00:00");
        assert_eq!(format_hms(5 * 3600 + 12 * 60 + 9), "05:12:09");
    }
}
