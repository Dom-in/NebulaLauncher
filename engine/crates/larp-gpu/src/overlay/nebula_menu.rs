// Adapted from VODKA v0.8.0 / larp-more-better v0.7.0, GPL-3.0-or-later
//! What F10 has to show: the settings menu's panel (`larp_hle::settings::menu`, the native menu's own) read into a [`MenuModel`], and the live
//! figures. How it looks is Nebula's own, in [`super::nebula_tiles`]. The card that says where a screenshot went is here too.

use std::sync::atomic::Ordering;
use std::sync::Mutex;

use super::canvas::{Canvas, FontStyle, Rect, TextAlign};
use super::nebula_fr::pick;
use super::nebula_tiles::{VISIBLE_ROWS, paint_menu};
#[cfg(test)]
pub(crate) use super::nebula_tiles::render_menu;
pub(crate) use super::nebula_tiles::MenuLayout;
use super::theme::{GlassTheme, blend, glass_theme, rgba};
use super::{Band, Panel, Place, Row, Span, Tone};

/// The figures at the top of F10.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct TelemetrySnapshot {
    pub(crate) fps: Option<f32>,
    pub(crate) frame_ms: Option<f32>,
    pub(crate) gpu_busy: Option<f32>,
    pub(crate) vram_used_gb: Option<f32>,
    pub(crate) vram_budget_gb: Option<f32>,
    pub(crate) output_label: Option<String>,
    pub(crate) upscaler_badge: Option<String>,
    pub(crate) fg_badge: Option<String>,
    pub(crate) rt_badge: Option<String>,
    pub(crate) hdr_badge: Option<String>,
}

impl TelemetrySnapshot {
    /// Captures live runtime telemetry from the GPU layer without blocking or
    /// issuing new heavy queries on the present thread.
    pub(crate) fn capture_live() -> Self {
        let sample = super::advisor::latest_sample();
        let perf_rate = super::perf::latest_rate();
        let (fps, frame_ms) = match perf_rate {
            Some((f, ms)) if f.is_finite() && f > 0.0 => (Some(f), Some(ms)),
            _ => match sample.and_then(|s| s.fps).filter(|f| f.is_finite() && *f > 0.0) {
                Some(f) => (Some(f), Some(1000.0 / f)),
                None => (None, None),
            },
        };
        let gpu_busy = sample
            .and_then(|s| s.gpu_busy)
            .or_else(super::perf::gpu_busy)
            .filter(|b| b.is_finite());

        let (vram_used_gb, vram_budget_gb) = match sample.and_then(|s| s.vram) {
            Some(u) if u.budget > 0 => (
                Some(u.used as f32 / (1u64 << 30) as f32),
                Some(u.budget as f32 / (1u64 << 30) as f32),
            ),
            _ => (None, None),
        };

        let output_label = crate::dlss::dispatch_sizes()
            .map(|[rw, rh, ow, oh]| {
                if rw == ow && rh == oh {
                    format!("{} {}", short_res(ow, oh), pick("natif", "native"))
                } else {
                    format!("{} \u{2192} {}", short_res(rw, rh), short_res(ow, oh))
                }
            })
            .or_else(|| crate::dlss::output_size().map(|(ow, oh)| short_res(ow, oh)));

        let upscaler_badge = crate::dlss::active_preset().map(|preset| format!("DLSS · {preset}"));

        let fg_badge = fg_badge(
            crate::xefg::badge(),
            crate::dlssfg::generated_each(),
            crate::dlssfg::running().map_or("FG", crate::dlssfg::Generator::name),
        );

        let rt_badge = if sample.is_some_and(|s| s.ray_reconstruction) {
            Some("RR ON".to_owned())
        } else if sample.is_some_and(|s| s.neural_rendering) {
            Some("NR ON".to_owned())
        } else {
            None
        };

        let hdr_badge = crate::hdr::hdr_active().then(|| "HDR10".to_owned());

        Self {
            fps,
            frame_ms,
            gpu_busy,
            vram_used_gb,
            vram_budget_gb,
            output_label,
            upscaler_badge,
            fg_badge,
            rt_badge,
            hdr_badge,
        }
    }
}

fn short_res(w: u32, h: u32) -> String {
    match (w, h) {
        (3840, 2160) => "4K".to_owned(),
        (2560, 1440) => "1440p".to_owned(),
        (3440, 1440) => "3440x1440".to_owned(),
        (1920, 1080) => "1080p".to_owned(),
        (1280, 720) => "720p".to_owned(),
        _ => format!("{w}x{h}"),
    }
}

/// Interactive visual control rendered on the right half of a setting row.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RowControl {
    /// Pill toggle switch (`ON` / `OFF`).
    Toggle { on: bool, is_default: bool },
    /// Recessed glass choice pill (`borderless`, `quality`, `DLSS`, etc.).
    Choice { value: String },
    /// Active inline segmented selector (`< value >`) with vector chevrons.
    SegmentedEdit { value: String },
    /// Tactile rounded slider with live value pill and clickable `[Reset]` pill.
    Slider {
        value_text: String,
        fraction: f32,
        start_col: u16,
        end_col: u16,
        reset_col: u16,
        reset_enabled: bool,
        editing: bool,
    },
    /// Environment-locked option (`LARP_*` override).
    EnvLocked { value: String },
    /// Live key/mouse rebind capture state.
    RebindListening { prompt: String },
}

/// One visible setting entry in the left Bento card.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MenuRowView {
    pub(crate) label: String,
    pub(crate) control: RowControl,
    pub(crate) when_text: String,
    pub(crate) when_tone: Tone,
    pub(crate) selected: bool,
    pub(crate) hovered: bool,
}

/// One keycap + label pair in the bottom hint footer bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HintItem {
    pub(crate) key: String,
    pub(crate) action: String,
}

/// What a setting can be, and which of it is now.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Choices {
    pub(crate) texts: Vec<String>,
    pub(crate) at: usize,
}

static CHOICES: Mutex<Option<(String, Choices)>> = Mutex::new(None);

/// What the chosen setting can be, `at` the present one: said before the panel is shown, which has the present one alone. `label`: the
/// setting's name in the panel, so that a list is never shown with another.
pub fn tell_choices(label: &str, texts: Vec<String>, at: usize) {
    *CHOICES.lock().unwrap_or_else(|e| e.into_inner()) = Some((label.to_owned(), Choices { texts, at }));
}

/// Semantic, theme-independent model rendered by [`render_menu`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MenuModel {
    pub(crate) tabs: Vec<String>,
    pub(crate) active_tab: usize,
    pub(crate) hovered_tab: Option<usize>,
    pub(crate) page_subtitle: String,
    pub(crate) cursor_one_based: usize,
    pub(crate) total_items: usize,
    pub(crate) scroll_top: usize,
    pub(crate) rows: Vec<MenuRowView>,
    /// All that the chosen setting can be, where the menu told ([`tell_choices`]).
    pub(crate) choices: Option<Choices>,
    pub(crate) selected_about: String,
    pub(crate) selected_effect: String,
    pub(crate) effect_tone: Tone,
    pub(crate) status_note: String,
    pub(crate) status_tone: Tone,
    pub(crate) limiter_text: String,
    pub(crate) limiter_tone: Tone,
    pub(crate) hints: Vec<HintItem>,
    pub(crate) telemetry: TelemetrySnapshot,
}

/// Routes the middle slot to the glass renderer. Only F10 has a menu model.
pub(crate) fn is_settings_menu(panel: &Panel) -> bool {
    is_f10(panel) || is_screenshot_toast(panel)
}

pub(crate) fn is_f10(panel: &Panel) -> bool {
    panel.columns >= 70
        && panel.rows.first().is_some_and(|r| {
            r.band == Band::Title
                && (!panel.tabs.is_empty() || r.spans.len() >= 2)
                && r.spans.first().is_some_and(|s| s.text.eq_ignore_ascii_case("Settings"))
        })
        && panel.rows.iter().filter(|r| r.band == Band::Rule).count() >= 2
}

impl MenuModel {
    /// Parses a live [`Panel`] from `larp_hle::settings::menu` into a structured
    /// [`MenuModel`] enriched with `telemetry`.
    pub(crate) fn from_panel(panel: &Panel, telemetry: TelemetrySnapshot) -> Option<Self> {
        if !is_f10(panel) {
            return None;
        }
        // Row 0: Title bar with tabs.
        let mut tabs = Vec::new();
        let mut active_tab = 0usize;
        for span in panel.rows[0].spans.iter().skip(1) {
            let trimmed = span.text.trim();
            let is_active =
                (trimmed.starts_with('[') && trimmed.ends_with(']')) || span.tone == Tone::Value;
            let name = trimmed
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
                .unwrap_or(trimmed)
                .trim()
                .to_owned();
            if is_active {
                active_tab = tabs.len();
            }
            tabs.push(name);
        }
        // (The title row has only the page's own name where the panel says them all.)
        if !panel.tabs.is_empty() {
            (tabs, active_tab) = (panel.tabs.clone(), panel.active_tab.min(panel.tabs.len() - 1));
        }
        if tabs.is_empty() {
            return None;
        }

        // Locate rule indices separating header, rows, inspector, and footer hints.
        let mut rules = panel
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| (r.band == Band::Rule).then_some(i));
        let r0 = rules.next()?;
        let r1 = rules.next()?;
        let r2 = rules.next().unwrap_or(panel.rows.len());

        // Header rows between title and first rule: Limiter + page subtitle/counter.
        let mut limiter_text = "measuring...".to_owned();
        let mut limiter_tone = Tone::Dim;
        let mut page_subtitle = String::new();
        let mut cursor_one_based = 1usize;
        let mut total_items = 0usize;

        for row in &panel.rows[1..r0] {
            if let Some(first) = row.spans.first() {
                if first.text.trim().eq_ignore_ascii_case("Limiter:") {
                    if let Some(val) = row.spans.get(1) {
                        limiter_text = val.text.trim().to_owned();
                        limiter_tone = val.tone;
                    }
                } else {
                    page_subtitle = first.text.trim().to_owned();
                    if let Some(counter) = row.spans.get(1)
                        && let Some((a, b)) = counter.text.trim().split_once('/')
                    {
                        cursor_one_based = a.trim().parse().unwrap_or(1);
                        total_items = b.trim().parse().unwrap_or(0);
                    }
                }
            }
        }

        // Visible setting rows between r0 and r1.
        let mut rows = Vec::with_capacity(VISIBLE_ROWS);
        let mut selected_in_view = 0usize;
        for row in &panel.rows[r0 + 1..r1] {
            match row.band {
                Band::Slider {
                    selected,
                    start,
                    end,
                    mark,
                } => {
                    let label = row
                        .spans
                        .first()
                        .map_or_else(String::new, |s| s.text.trim().to_owned());
                    let value_text = row
                        .spans
                        .get(1)
                        .map_or_else(String::new, |s| s.text.trim().to_owned());
                    let reset_span = row.spans.get(2);
                    let reset_col = reset_span.map_or(60, |s| s.column);
                    let reset_enabled = reset_span.is_some_and(|s| s.tone != Tone::Dim);
                    let (when_text, when_tone) = row
                        .spans
                        .get(3)
                        .map_or_else(|| ("now".to_owned(), Tone::Now), |s| {
                            (s.text.trim().to_owned(), s.tone)
                        });
                    if selected {
                        selected_in_view = rows.len();
                    }
                    rows.push(MenuRowView {
                        label,
                        control: RowControl::Slider {
                            value_text,
                            fraction: f32::from(mark) / f32::from(u16::MAX),
                            start_col: start,
                            end_col: end,
                            reset_col,
                            reset_enabled,
                            editing: selected,
                        },
                        when_text,
                        when_tone,
                        selected,
                        hovered: false,
                    });
                }
                Band::Plain | Band::Selected => {
                    if row.spans.is_empty() {
                        continue;
                    }
                    let selected = row.band == Band::Selected;
                    if selected {
                        selected_in_view = rows.len();
                    }
                    let label = row.spans[0].text.trim().to_owned();
                    let val_span = row.spans.get(1);
                    let when_span = row.spans.get(2);
                    let val_text = val_span.map_or("", |s| s.text.trim());
                    let val_tone = val_span.map_or(Tone::Value, |s| s.tone);
                    let when_text = when_span.map_or_else(String::new, |s| s.text.trim().to_owned());
                    let when_tone = when_span.map_or(Tone::Dim, |s| s.tone);

                    let control = classify_row_control(val_text, val_tone, &when_text);
                    rows.push(MenuRowView {
                        label,
                        control,
                        when_text,
                        when_tone,
                        selected,
                        hovered: false,
                    });
                }
                _ => {}
            }
        }

        if total_items == 0 {
            total_items = rows.len();
        }
        let scroll_top = cursor_one_based
            .saturating_sub(1)
            .saturating_sub(selected_in_view);

        // Inspector rows between r1 and r2: 2 about lines, 2 effect lines, 1 status line.
        let inspector = &panel.rows[r1 + 1..r2.min(panel.rows.len())];
        let join_lines = |slice: &[super::Row]| -> (String, Tone) {
            let mut out = String::new();
            let mut tone = Tone::Text;
            for r in slice {
                if let Some(s) = r.spans.first() {
                    let t = s.text.trim();
                    if !t.is_empty() {
                        if out.is_empty() {
                            tone = s.tone;
                        } else {
                            out.push(' ');
                        }
                        out.push_str(t);
                    }
                }
            }
            (out, tone)
        };
        let about_end = inspector.len().min(2);
        let effect_end = inspector.len().min(4);
        let (selected_about, _) = join_lines(&inspector[..about_end]);
        let (selected_effect, effect_tone) = join_lines(&inspector[about_end..effect_end]);
        let (status_note, status_tone) = if inspector.len() > 4 {
            join_lines(&inspector[4..])
        } else {
            (String::new(), Tone::Dim)
        };

        // Footer hints after r2.
        let hints_raw = panel
            .rows
            .get(r2 + 1)
            .and_then(|r| r.spans.first())
            .map_or("", |s| s.text.trim());
        let hints = parse_hints(hints_raw);

        let chosen = rows.iter().find(|r: &&MenuRowView| r.selected).map(|r| r.label.clone());
        let told = CHOICES.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let choices = told.filter(|(label, _)| Some(label) == chosen.as_ref()).map(|(_, choices)| choices);

        Some(Self {
            tabs,
            choices,
            active_tab,
            hovered_tab: None,
            page_subtitle,
            cursor_one_based,
            total_items,
            scroll_top,
            rows,
            selected_about,
            selected_effect,
            effect_tone,
            status_note,
            status_tone,
            limiter_text,
            limiter_tone,
            hints,
            telemetry,
        })
    }

    pub(crate) fn selected_row(&self) -> Option<&MenuRowView> {
        self.rows.iter().find(|r| r.selected).or_else(|| self.rows.first())
    }
}

fn classify_row_control(val_text: &str, val_tone: Tone, when_text: &str) -> RowControl {
    if when_text.eq_ignore_ascii_case("listening")
        || (val_text.starts_with('[') && val_text.contains("Press"))
    {
        return RowControl::RebindListening {
            prompt: val_text
                .trim_matches(|c| c == '[' || c == ']')
                .trim()
                .to_owned(),
        };
    }
    if let Some(inner) = val_text
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
    {
        return RowControl::SegmentedEdit {
            value: inner.trim().to_owned(),
        };
    }
    if val_tone == Tone::Fixed || when_text.eq_ignore_ascii_case("environment") {
        return RowControl::EnvLocked {
            value: val_text.to_owned(),
        };
    }
    if val_text.eq_ignore_ascii_case("on") {
        return RowControl::Toggle {
            on: true,
            is_default: false,
        };
    }
    if val_text.eq_ignore_ascii_case("off") {
        return RowControl::Toggle {
            on: false,
            is_default: false,
        };
    }
    if val_text.eq_ignore_ascii_case("default (on)") {
        return RowControl::Toggle {
            on: true,
            is_default: true,
        };
    }
    if val_text.eq_ignore_ascii_case("default (off)") {
        return RowControl::Toggle {
            on: false,
            is_default: true,
        };
    }
    RowControl::Choice {
        value: val_text.to_owned(),
    }
}

fn parse_hints(raw: &str) -> Vec<HintItem> {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("mouse1") || lower.contains("delete clear") {
        return vec![
            HintItem { key: "Key / Mouse".into(), action: "Bind".into() },
            HintItem { key: "Del".into(), action: "Clear".into() },
            HintItem { key: "Esc".into(), action: "Cancel".into() },
        ];
    }
    if lower.contains("down reset") {
        return vec![
            HintItem { key: "Left/Right".into(), action: "Adjust".into() },
            HintItem { key: "Down".into(), action: "Reset".into() },
            HintItem { key: "Enter / A".into(), action: "Save".into() },
            HintItem { key: "Esc / B".into(), action: "Cancel".into() },
        ];
    }
    if lower.contains("preview") && lower.contains("cancel") {
        return vec![
            HintItem {
                key: "Left/Right".into(),
                action: "Preview".into(),
            },
            HintItem {
                key: "Enter / A".into(),
                action: "Keep".into(),
            },
            HintItem {
                key: "Esc / B".into(),
                action: "Cancel".into(),
            },
        ];
    }
    if lower.contains("choose") && lower.contains("cancel") {
        return vec![
            HintItem { key: "Left/Right".into(), action: "Choose".into() },
            HintItem { key: "Enter / A".into(), action: "Apply".into() },
            HintItem { key: "Esc / B".into(), action: "Cancel".into() },
        ];
    }
    vec![
        HintItem { key: "Arrows / D-Pad".into(), action: "Navigate".into() },
        HintItem { key: "Tab / L1 R1".into(), action: "Page".into() },
        HintItem { key: "Enter / A".into(), action: "Toggle / Edit".into() },
        HintItem { key: "Esc / B".into(), action: "Close".into() },
        HintItem { key: "F10".into(), action: "Hide".into() },
    ]
}

// ============================================================================
// Exact Layout Geometry & Hit-Testing (Single Source of Truth)
// ============================================================================

/// Exact slider pixel bounds in output-frame coordinates (used by
/// `overlay::menu_slider_column` so mouse dragging & `[Reset]` clicks align to
/// the exact painted Nebula slider!).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SliderHitBox {
    pub(crate) row_index: usize,
    pub(crate) row_rect: Rect,
    pub(crate) track_rect: Rect,
    pub(crate) reset_rect: Rect,
    pub(crate) start_col: f32,
    pub(crate) end_col: f32,
    pub(crate) reset_col: f32,
}

/// Interactive hit target inside the rendered Nebula F10 menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HitTarget {
    Tab(usize),
    Row(usize),
    /// Something the chosen setting can be, so many steps from the present one.
    Choice(i32),
    SliderTrack(usize),
    SliderReset(usize),
}

// Repeated telemetry refreshes can reuse the parsed panel and its hit boxes.
// Panel equality includes every span, tone and band (including restart notices).
struct LiveMenu {
    source: Panel,
    size: (u32, u32),
    model: MenuModel,
    layout: MenuLayout,
}

fn render_live_menu(
    panel: &Panel,
    w: u32,
    h: u32,
    theme: &GlassTheme,
    telemetry: TelemetrySnapshot,
) -> Option<(Canvas, MenuLayout)> {
    thread_local! {
        static LAST: std::cell::RefCell<Option<LiveMenu>> = const { std::cell::RefCell::new(None) };
    }
    LAST.with_borrow_mut(|slot| {
        if let Some(last) = slot.as_mut().filter(|last| last.source == *panel) {
            if last.size != (w, h) {
                last.layout = MenuLayout::compute(&last.model, w, h)?;
                last.size = (w, h);
            }
            last.model.telemetry = telemetry;
        } else {
            let model = MenuModel::from_panel(panel, telemetry)?;
            let layout = MenuLayout::compute(&model, w, h)?;
            *slot = Some(LiveMenu { source: panel.clone(), size: (w, h), model, layout });
        }
        let last = slot.as_ref()?;
        Some((paint_menu(&last.model, &last.layout, theme), last.layout.clone()))
    })
}

fn fg_badge(xess: Option<String>, extra: u32, name: &str) -> Option<String> {
    xess.or_else(|| (extra > 0).then(|| format!("{name} FG {}x", extra + 1)))
}

/// A status line a restart would change starts with this (`larp_gpu::xefg::menu_status`).
const RESTART_PREFIX: &str = "restart required";

/// Whether a status says that only a restart can start what was chosen: F10 never shows that as running.
pub(super) fn is_restart(note: &str) -> bool {
    note.trim().get(..RESTART_PREFIX.len()).is_some_and(|head| head.eq_ignore_ascii_case(RESTART_PREFIX))
}

pub(super) fn compact_when<'a>(raw: &'a str, tone: Tone, theme: &GlassTheme) -> (&'a str, [u8; 3]) {
    let p = &theme.palette;
    match raw.trim().to_ascii_lowercase().as_str() {
        "now" => ("live", p.ok),
        "now, resets" => ("reset", theme.accent_cool),
        "next start" => ("restart", p.warn),
        "environment" => ("env", p.warn),
        "rebind" => ("rebind", p.fg_muted),
        "listening" => ("listen", p.warn),
        _ => (raw.trim(), tone_rgb(tone, theme)),
    }
}

pub(super) fn tone_rgb(t: Tone, theme: &GlassTheme) -> [u8; 3] {
    let p = &theme.palette;
    match t {
        Tone::Heading => p.fg,
        Tone::Text => p.text(),
        Tone::Dim => p.fg_muted,
        Tone::Value => theme.accent_primary,
        Tone::Fixed => p.warn,
        Tone::Now => p.ok,
        Tone::Later => p.warn,
        Tone::Rgb(rgb) => rgb,
    }
}

// Adapted from larp-more-better v0.7.0, GPL-3.0-or-later (862f596).
// The middle slot is the only public, alpha-blended panel path. Use a
// two-row panel so the legacy renderer also has a readable fallback. F10
// takes precedence, including when it replaces an already visible toast.
const SCREENSHOT_TOAST_COLUMNS: u16 = 56;
const TOAST_W: f32 = 560.0;

fn is_screenshot_toast(panel: &Panel) -> bool {
    panel.columns == SCREENSHOT_TOAST_COLUMNS
        && matches!(&panel.rows[..], [header, body]
            if header.band == Band::Title && header.spans.len() == 2
            && header.spans[1].column == 48 && body.band == Band::Plain
            && body.spans.len() == 1)
}

struct ToastGuard(u64);

impl Drop for ToastGuard {
    fn drop(&mut self) {
        let slot = &super::SLOTS[Place::Middle as usize];
        let current = slot.panel.lock().unwrap_or_else(|e| e.into_inner());
        if current
            .as_ref()
            .is_some_and(|(number, _)| *number == self.0)
        {
            super::hide();
        }
        drop(current);
        let mut cached = TOAST_CARD.lock().unwrap_or_else(|e| e.into_inner());
        if cached.as_ref().is_some_and(|card| card.number == self.0) {
            *cached = None;
        }
    }
}

struct ToastCard {
    number: u64,
    panel: Panel,
    compact: Canvas,
    first_upload: Option<Canvas>,
}

static TOAST_CARD: Mutex<Option<ToastCard>> = Mutex::new(None);

impl Panel {
    fn screenshot(heading: &str, path: &str, badge: &str, hdr: bool) -> Self {
        Self {
            columns: SCREENSHOT_TOAST_COLUMNS,
            tabs: Vec::new(),
            active_tab: 0,
            rows: vec![
                Row {
                    band: Band::Title,
                    spans: vec![
                        Span {
                            column: 0,
                            text: heading.into(),
                            tone: Tone::Heading,
                        },
                        Span {
                            column: 48,
                            text: badge.into(),
                            tone: if hdr { Tone::Later } else { Tone::Value },
                        },
                    ],
                },
                Row {
                    band: Band::Plain,
                    spans: vec![Span {
                        column: 0,
                        text: path.into(),
                        tone: Tone::Text,
                    }],
                },
            ],
        }
    }

    /// Shows a brief top-centered glass notification with the saved PNG path.
    /// Does not disturb an open F10 menu or another active toast.
    pub fn try_show_screenshot(
        heading: &str,
        path: &str,
        badge: &str,
        hdr: bool,
    ) -> Option<impl Drop + use<>> {
        let panel = Self::screenshot(heading, path, badge, hdr);
        Self::try_show_toast(panel)
    }

    fn try_show_toast(panel: Panel) -> Option<impl Drop + use<>> {
        if super::menu_shown() {
            return None;
        }
        let slot = &super::SLOTS[Place::Middle as usize];
        let previous = slot
            .panel
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|(number, _)| *number);
        // Rasterize text, gradients and shadows before publishing to Present.
        let height = crate::dlss::output_size()
            .map(|(_, h)| h)
            .or_else(|| crate::host::shown_dpi().map(|(_, h)| h))
            .filter(|h| (360..=16384).contains(h))
            .unwrap_or(1080);
        let scale = toast_scale(height);
        let compact = draw_screenshot(&panel, scale, glass_theme());
        let first_upload = (!super::legacy_menu_forced())
            .then(|| top_centered(compact.clone(), height, TOAST_W));
        let mut current = slot.panel.lock().unwrap_or_else(|e| e.into_inner());
        if super::menu_shown() || current.as_ref().map(|(n, _)| *n) != previous {
            return None;
        }
        let number = super::NUMBER.fetch_add(1, Ordering::Relaxed) + 1;
        *TOAST_CARD.lock().unwrap_or_else(|e| e.into_inner()) = Some(ToastCard {
            number,
            panel: panel.clone(),
            compact,
            first_upload,
        });
        *current = Some((number, panel));
        super::mark_shown(Place::Middle);
        Some(ToastGuard(number))
    }
}

fn draw_screenshot(panel: &Panel, s: f32, theme: &GlassTheme) -> Canvas {
    let header = &panel.rows[0].spans;
    let badge = &header[1];
    let accent = if badge.tone == Tone::Later {
        theme.accent_warm
    } else {
        theme.accent_primary
    };
    let mut canvas = Canvas::new((TOAST_W * s).round() as u32, (108.0 * s).ceil() as u32);
    let r = |x, y, w, h| Rect::new(x * s, y * s, w * s, h * s);
    let card = r(12.0, 10.0, 536.0, 84.0);
    let radius = 22.0 * s;
    canvas.drop_shadow_rounded_rect(
        card,
        radius,
        11.0 * s,
        3.0 * s,
        theme.shadow_rgb,
        theme.shadow_alpha,
    );
    canvas.fill_rounded_rect_grad_v(card, radius, theme.shell_top, theme.shell_bottom);
    canvas.fill_radial_glow(
        50.0 * s,
        28.0 * s,
        180.0 * s,
        102.0 * s,
        rgba(accent, 45),
        card,
        radius,
    );
    canvas.fill_rounded_rect_stops_h(r(35.0, 10.0, 490.0, 2.0), s, &theme.horizon_stops);

    // Camera silhouette inside a tinted medal.
    let ink = rgba(blend(accent, theme.palette.fg, 0.32), 255);
    canvas.fill_circle(58.0 * s, 52.0 * s, 27.0 * s, rgba(accent, 34));
    canvas.stroke_circle(58.0 * s, 52.0 * s, 27.0 * s, s, rgba(accent, 120));
    canvas.fill_rounded_rect(r(43.0, 44.0, 30.0, 20.0), 4.0 * s, ink);
    canvas.fill_rounded_rect(r(50.0, 40.0, 12.0, 6.0), 2.0 * s, ink);
    canvas.fill_circle(58.0 * s, 54.0 * s, 6.0 * s, rgba(theme.palette.bg, 255));
    canvas.stroke_circle(58.0 * s, 54.0 * s, 6.0 * s, 1.5 * s, rgba(theme.palette.fg, 220));
    canvas.fill_circle(58.0 * s, 54.0 * s, 2.5 * s, ink);

    canvas.draw_text_ellipsis(
        101.0 * s,
        28.0 * s,
        345.0 * s,
        FontStyle::UiSemi,
        14.0 * s,
        ink,
        &header[0].text,
    );
    canvas.draw_text_ellipsis(
        100.0 * s,
        50.0 * s,
        345.0 * s,
        FontStyle::UiBold,
        15.0 * s,
        rgba(theme.palette.fg, 255),
        &panel.rows[1].spans[0].text,
    );
    let chip = r(459.0, 35.0, 72.0, 34.0);
    canvas.fill_rounded_rect(chip, 17.0 * s, rgba(accent, 34));
    let font = if badge.text.len() > 4 { 14.0 } else { 17.0 };
    let (_, h) = Canvas::measure_text(FontStyle::Numeric, font * s, &badge.text);
    canvas.draw_text(
        495.0 * s,
        chip.center_y() - h * 0.5,
        FontStyle::Numeric,
        font * s,
        rgba(theme.palette.fg, 255),
        TextAlign::Center,
        &badge.text,
    );
    canvas
}

fn toast_scale(height: u32) -> f32 {
    (height as f32 / 1080.0).clamp(0.75, 1.75)
}

// The compositor centers its upload. Extend only the narrow transparent
// strip below the card to anchor it at the top, clear of the reticle.
// Never add padding to the opaque copy fallback.
fn top_centered(mut card: Canvas, out_h: u32, card_w: f32) -> Canvas {
    let scale = card.width as f32 / card_w;
    card.height = out_h - 2 * (24.0 * scale).round() as u32;
    card.pixels
        .resize(card.width as usize * card.height as usize, [0; 4]);
    card
}

fn toast_canvas(
    panel: &Panel,
    out_w: u32,
    out_h: u32,
    blended: bool,
) -> Option<(Canvas, MenuLayout)> {
    if out_w < 640 || out_h < 360 {
        return None;
    }
    let scale = toast_scale(out_h).min(out_w as f32 / TOAST_W);
    // Move the prebuilt upload into the first present. Repaints on the F10
    // telemetry worker reuse the small card without rasterizing text.
    let ready = TOAST_CARD
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .filter(|c| c.panel == *panel && c.compact.width == (TOAST_W * scale).round() as u32)
        .map(|c| {
            if blended && let Some(upload) = c.first_upload.take() {
                return upload;
            }
            c.compact.clone()
        });
    let mut canvas = ready.unwrap_or_else(|| draw_screenshot(panel, scale, glass_theme()));
    if blended {
        canvas = top_centered(canvas, out_h, TOAST_W);
    }
    let layout = MenuLayout {
        scale,
        canvas_w: canvas.width,
        canvas_h: canvas.height,
        origin_x: ((out_w - canvas.width) / 2) as f32,
        origin_y: ((out_h - canvas.height) / 2) as f32,
        ..MenuLayout::default()
    };
    Some((canvas, layout))
}

/// Fast premultiplied RGBA render for hardware alpha-blended presentation:
/// skips both CPU un-premultiply division AND the unused opaque RGB fallback.
pub(crate) fn paint_settings_panel_premul(
    panel: &Panel,
    out_w: u32,
    out_h: u32,
) -> Option<(u32, u32, Vec<[u8; 4]>, MenuLayout)> {
    if is_screenshot_toast(panel) {
        let (canvas, layout) = toast_canvas(panel, out_w, out_h, true)?;
        return Some((canvas.width, canvas.height, canvas.pixels, layout));
    }
    let theme = glass_theme();
    let (canvas, layout) = render_live_menu(panel, out_w, out_h, theme, TelemetrySnapshot::capture_live())?;
    Some((canvas.width, canvas.height, canvas.pixels, layout))
}

/// Renders a live [`Panel`] using the Nebula Glassmorphism Bento renderer if
/// it is a settings menu, returning straight-alpha RGBA pixels, solid fallback
/// RGB pixels, and its computed [`MenuLayout`].
#[allow(dead_code)]
pub(crate) fn paint_settings_panel(
    panel: &Panel,
    out_w: u32,
    out_h: u32,
) -> Option<(u32, u32, Vec<[u8; 4]>, Vec<[u8; 3]>, MenuLayout)> {
    let theme = glass_theme();
    let (canvas, layout) = render_live_menu(panel, out_w, out_h, theme, TelemetrySnapshot::capture_live())?;
    let rgba = canvas.to_straight_rgba();
    let rgb = canvas.composite_over_rgb(theme.palette.bg);
    Some((canvas.width, canvas.height, rgba, rgb, layout))
}

/// Solid-RGB fallback render when the D3D12 alpha-blend pipeline is unavailable.
pub(crate) fn paint_settings_panel_solid(
    panel: &Panel,
    out_w: u32,
    out_h: u32,
) -> Option<(u32, u32, Vec<[u8; 3]>, MenuLayout)> {
    if is_screenshot_toast(panel) {
        let (canvas, layout) = toast_canvas(panel, out_w, out_h, false)?;
        let rgb = canvas.composite_over_rgb(glass_theme().palette.bg);
        return Some((canvas.width, canvas.height, rgb, layout));
    }
    let theme = glass_theme();
    let (canvas, layout) = render_live_menu(panel, out_w, out_h, theme, TelemetrySnapshot::capture_live())?;
    let rgb = canvas.composite_over_rgb(theme.palette.bg);
    Some((canvas.width, canvas.height, rgb, layout))
}

/// Pure-Rust PNG encoder (`zlib_rs` + CRC32) for test visual previews.
#[cfg(test)]
pub(crate) fn encode_png_rgb(width: u32, height: u32, rgb: &[[u8; 3]]) -> Vec<u8> {
    assert_eq!(rgb.len(), (width * height) as usize);
    let mut raw = Vec::with_capacity((height as usize) * (1 + width as usize * 3));
    for y in 0..height as usize {
        raw.push(0u8); // Filter type 0 (None)
        for &[r, g, b] in &rgb[y * width as usize..(y + 1) * width as usize] {
            raw.extend_from_slice(&[r, g, b]);
        }
    }
    let mut compressed = vec![0u8; raw.len() + raw.len() / 16 + 128];
    let config = zlib_rs::DeflateConfig::new(6);
    let (out_slice, rc) = zlib_rs::compress_slice(&mut compressed, &raw, config);
    assert_eq!(rc, zlib_rs::ReturnCode::Ok, "zlib compress failed: {rc:?}");
    let idat = out_slice.to_vec();

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in bytes {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }
    fn push_chunk(dst: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
        dst.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = dst.len();
        dst.extend_from_slice(&kind);
        dst.extend_from_slice(data);
        let crc = crc32(&dst[start..]);
        dst.extend_from_slice(&crc.to_be_bytes());
    }

    let mut png = Vec::with_capacity(idat.len() + 128);
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 2; // color type: Truecolor RGB
    push_chunk(&mut png, *b"IHDR", &ihdr);
    push_chunk(&mut png, *b"IDAT", &idat);
    push_chunk(&mut png, *b"IEND", &[]);
    png
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::overlay::theme::OverlayPalette;
    use crate::overlay::{Row, Span};

    pub(crate) fn sample_panel_picture_page() -> Panel {
        let span = |column: u16, text: &str, tone: Tone| Span {
            column,
            text: text.to_owned(),
            tone,
        };
        let row = |band: Band, spans: Vec<Span>| Row { band, spans };
        Panel {
            tabs: Vec::new(),
            active_tab: 0,
            columns: 76,
            rows: vec![
                row(
                    Band::Title,
                    vec![
                        span(1, "Settings", Tone::Heading),
                        span(34, "[Picture]", Tone::Value),
                        span(44, " HDR & FX ", Tone::Dim),
                        span(55, " Untested ", Tone::Dim),
                        span(66, " Controls ", Tone::Dim),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(1, "Limiter:", Tone::Dim),
                        span(
                            10,
                            "GPU (96% busy) - enable Frame Gen or lower DLSS mode",
                            Tone::Value,
                        ),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(1, "Display, performance, upscaling, and world density.", Tone::Dim),
                        span(66, "3/19", Tone::Dim),
                    ],
                ),
                row(Band::Rule, vec![]),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Display mode", Tone::Text),
                        span(34, "borderless", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Frame-rate cap", Tone::Text),
                        span(34, "60 fps", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Selected,
                    vec![
                        span(2, "Upscaler mode", Tone::Heading),
                        span(34, "< quality >", Tone::Value),
                        span(60, "now, resets", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Upscaler", Tone::Text),
                        span(34, "DLSS", Tone::Value),
                        span(60, "now, resets", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Ray Reconstruction", Tone::Text),
                        span(34, "on", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Neural Rendering", Tone::Text),
                        span(34, "default (off)", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Frame generation", Tone::Text),
                        span(34, "2x", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "NVIDIA Reflex", Tone::Text),
                        span(34, "on + boost", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Reflex 2 Frame Warp", Tone::Text),
                        span(34, "off", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Slider {
                        selected: false,
                        start: 34,
                        end: 57,
                        mark: 41_000,
                    },
                    vec![
                        span(2, "First-person FOV", Tone::Text),
                        span(21, "96 deg", Tone::Value),
                        span(60, "[Reset]", Tone::Text),
                        span(70, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Texture detail", Tone::Text),
                        span(34, "high", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Sharpening", Tone::Text),
                        span(34, "0.25", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Reflection quality", Tone::Text),
                        span(34, "ultra", Tone::Fixed),
                        span(60, "environment", Tone::Fixed),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Crowd density", Tone::Text),
                        span(34, "100%", Tone::Value),
                        span(60, "next start", Tone::Later),
                    ],
                ),
                row(Band::Rule, vec![]),
                row(
                    Band::Plain,
                    vec![span(
                        1,
                        "Render scale fed into DLSS, FSR, or XeSS before upscaling to output size.",
                        Tone::Text,
                    )],
                ),
                row(
                    Band::Plain,
                    vec![span(
                        1,
                        "Quality delivers crisp 4K detail while freeing significant GPU headroom.",
                        Tone::Text,
                    )],
                ),
                row(
                    Band::Plain,
                    vec![span(
                        1,
                        "Takes effect at once via the layer's live frame reset on confirmation.",
                        Tone::Now,
                    )],
                ),
                row(Band::Plain, vec![span(1, "", Tone::Now)]),
                row(
                    Band::Plain,
                    vec![span(
                        1,
                        "Active: DLSS 4.0 Super Resolution (Preset K) + Ray Reconstruction.",
                        Tone::Later,
                    )],
                ),
                row(Band::Rule, vec![]),
                row(
                    Band::Plain,
                    vec![span(
                        1,
                        "Up/Down move   Left/Right page   A/Enter change   B/Esc close   F10 hide",
                        Tone::Dim,
                    )],
                ),
            ],
        }
    }

    pub(crate) fn sample_telemetry() -> TelemetrySnapshot {
        TelemetrySnapshot {
            fps: Some(39.2),
            frame_ms: Some(25.5),
            gpu_busy: Some(96.0),
            vram_used_gb: Some(12.8),
            vram_budget_gb: Some(16.0),
            output_label: Some("Native 4K".to_owned()),
            upscaler_badge: Some("DLSS · Preset K".to_owned()),
            fg_badge: Some("FG 2x".to_owned()),
            rt_badge: Some("RT ON".to_owned()),
            hdr_badge: Some("HDR10".to_owned()),
        }
    }

    #[test]
    fn canvas_primitives_clip_blend_and_stay_bounds_safe() {
        let theme = GlassTheme::from_palette(OverlayPalette::NEBULA);
        let mut canvas = Canvas::new(240, 140);

        // SDF rounded rect interior/boundary/exterior sign check.
        let box_r = Rect::new(20.0, 20.0, 100.0, 60.0);
        assert!(crate::overlay::canvas::sdf_rounded_rect(70.0, 50.0, box_r, 12.0) < -10.0);
        assert!(crate::overlay::canvas::sdf_rounded_rect(5.0, 5.0, box_r, 12.0) > 10.0);
        // Corner outside rounded radius must have positive distance even inside AABB.
        assert!(crate::overlay::canvas::sdf_rounded_rect(20.5, 20.5, box_r, 12.0) > 0.0);

        // Clip rect strictly prevents drawing outside the clip window.
        canvas.push_clip(Rect::new(40.0, 30.0, 60.0, 40.0));
        canvas.fill_rounded_rect(Rect::new(0.0, 0.0, 240.0, 140.0), 8.0, [255, 116, 190, 255]);
        canvas.pop_clip();
        assert_eq!(canvas.pixels[0], [0, 0, 0, 0], "pixel outside clip must remain transparent");
        assert_eq!(
            canvas.pixels[(45 * 240 + 60) as usize],
            [255, 116, 190, 255],
            "pixel inside clip must be painted"
        );

        // Gradients, glass borders, pill switch, slider, emblem, and out-of-bounds coords.
        canvas.fill_rounded_rect_grad_v(Rect::new(10.0, 10.0, 220.0, 120.0), 14.0, [10, 20, 48, 220], [5, 12, 28, 235]);
        canvas.stroke_glass_rect(Rect::new(10.0, 10.0, 220.0, 120.0), 14.0, 1.0, theme.border_card, theme.top_sheen);
        canvas.draw_pill_switch(Rect::new(150.0, 24.0, 44.0, 22.0), true, true, &theme);
        canvas.draw_pill_switch(Rect::new(150.0, 54.0, 44.0, 22.0), false, false, &theme);
        canvas.draw_slider(Rect::new(30.0, 96.0, 140.0, 6.0), 0.65, true, &theme);
        super::super::nebula_draw::emblem(&mut canvas, Rect::new(24.0, 24.0, 32.0, 32.0), &theme);

        // Degenerate / negative / NaN / huge bounds must never panic.
        canvas.fill_rounded_rect(Rect::new(-500.0, -500.0, 10.0, 10.0), 4.0, [255, 0, 0, 255]);
        canvas.fill_rounded_rect(Rect::new(f32::NAN, 0.0, 50.0, 50.0), 4.0, [255, 0, 0, 255]);
        canvas.fill_rounded_rect(Rect::new(0.0, 0.0, 0.0, 0.0), 4.0, [255, 0, 0, 255]);
        canvas.drop_shadow_rounded_rect(Rect::new(10.0, 10.0, 50.0, 50.0), 8.0, 0.0, 0.0, [0, 0, 0], 0.5);

        // Straight-alpha roundtrip and opaque RGB compositing preserve bounds.
        let straight = canvas.to_straight_rgba();
        assert_eq!(straight.len(), 240 * 140);
        let solid = canvas.composite_over_rgb([7, 20, 43]);
        assert_eq!(solid.len(), 240 * 140);
    }

    #[test]
    fn the_frame_generation_pill_never_claims_xess_while_it_does_not_generate() {
        // XeSS is in play: its own word, whatever the layer's generator says.
        assert_eq!(fg_badge(Some("XeSS FG 2x".into()), 0, "DLSS"), Some("XeSS FG 2x".into()));
        assert_eq!(fg_badge(Some("XeSS FG waiting".into()), 0, "FG"), Some("XeSS FG waiting".into()));
        assert_eq!(fg_badge(Some("XeSS FG failed".into()), 0, "FG"), Some("XeSS FG failed".into()));
        // Not in play (or FSR stands in for it): the layer's generator at its rate, none at 1x.
        assert_eq!(fg_badge(None, 1, "FSR"), Some("FSR FG 2x".into()));
        assert_eq!(fg_badge(None, 3, "DLSS"), Some("DLSS FG 4x".into()));
        assert_eq!(fg_badge(None, 0, "DLSS"), None);
        // In a test run XeSS never presents: its pill is none.
        assert_eq!(crate::xefg::badge(), None);
    }

    #[test]
    fn live_menu_tracks_telemetry_resize_and_restart_changes() {
        let mut panel = sample_panel_picture_page();
        let theme = GlassTheme::from_palette(OverlayPalette::NEBULA);
        let check = |panel: &Panel, w, h, telemetry: TelemetrySnapshot| {
            let model = MenuModel::from_panel(panel, telemetry.clone()).unwrap();
            let (expected, _) = render_menu(&model, w, h, &theme).unwrap();
            let (actual, layout) = render_live_menu(panel, w, h, &theme, telemetry).unwrap();
            assert!(actual.pixels == expected.pixels);
            assert!(!layout.row_rects.spilled());
        };
        check(&panel, 1280, 720, TelemetrySnapshot::default());
        check(&panel, 1280, 720, sample_telemetry());
        check(&panel, 1600, 900, sample_telemetry());
        let rule = panel.rows.iter().rposition(|r| r.band == Band::Rule).unwrap();
        panel.rows[rule - 1].spans[0].text = "Restart required: XeSS FG 2x".into();
        check(&panel, 1600, 900, sample_telemetry());
    }

    #[test]
    fn a_restart_required_status_is_a_banner() {
        for note in ["", "   ", "DLSS Preset K, 2x.", "XeSS FG 3.0.2 generates 2x", "R\u{e9}", "Restart"] {
            assert!(!is_restart(note), "{note}");
        }
        for note in [
            "Restart required: XeSS FG 2x starts with the game.",
            "  restart required: XeSS FG could not start this session (initialization (-3)).",
            "RESTART REQUIRED",
        ] {
            assert!(is_restart(note), "{note}");
        }

        // The F10 report: XeSS picked, the status line says why it is not running; the card renders it.
        let mut panel = sample_panel_picture_page();
        let note = "Restart required: XeSS FG could not start this session (initialization (-3)). FSR frame generation stands in until then.";
        let rule = panel.rows.iter().rposition(|r| r.band == Band::Rule).unwrap();
        panel.rows[rule - 1] = Row { band: Band::Plain, spans: vec![Span { column: 1, text: note.into(), tone: Tone::Later }] };
        let model = MenuModel::from_panel(&panel, sample_telemetry()).unwrap();
        assert_eq!(model.status_note, note);
        assert!(is_restart(&model.status_note));
        let theme = GlassTheme::from_palette(OverlayPalette::NEBULA);
        assert!(render_menu(&model, 1920, 1080, &theme).is_some());
    }

    #[test]
    fn panel_parser_extracts_tabs_controls_slider_inspector_and_hints() {
        let panel = sample_panel_picture_page();
        assert!(is_settings_menu(&panel));
        let model = MenuModel::from_panel(&panel, sample_telemetry()).expect("valid menu model");
        assert_eq!(model.tabs, vec!["Picture", "HDR & FX", "Untested", "Controls"]);
        assert_eq!(model.active_tab, 0);
        assert_eq!(model.cursor_one_based, 3);
        assert_eq!(model.total_items, 19);
        assert_eq!(model.rows.len(), 14);
        assert!(matches!(model.rows[2].control, RowControl::SegmentedEdit { ref value } if value == "quality"));
        assert!(matches!(model.rows[4].control, RowControl::Toggle { on: true, is_default: false }));
        assert!(matches!(model.rows[5].control, RowControl::Toggle { on: false, is_default: true }));
        assert!(matches!(model.rows[9].control, RowControl::Slider { reset_enabled: true, .. }));
        assert!(matches!(model.rows[12].control, RowControl::EnvLocked { ref value } if value == "ultra"));
        assert!(model.selected_about.contains("DLSS"));
        assert!(model.selected_effect.contains("frame reset"));
        assert!(model.status_note.contains("Preset K"));
        assert!(model.limiter_text.contains("GPU (96% busy)"));
        assert!(!model.hints.is_empty());

        // Minimal non-menu panels must NOT be hijacked by the Nebula menu parser.
        let minimal = Panel {
            tabs: Vec::new(),
            active_tab: 0,
            columns: 76,
            rows: vec![
                Row { band: Band::Title, spans: vec![] },
                Row { band: Band::Rule, spans: vec![] },
            ],
        };
        assert!(!is_settings_menu(&minimal));
    }

    #[test]
    fn live_visual_choices_keep_the_glass_controls_and_preview_hints() {
        for value in [
            "+0.25 EV",
            "D",
            "E",
            "F",
            "1000 nits",
            "RenoDX",
            "Follow upscaler",
        ] {
            let edit = format!("< {value} >");
            assert_eq!(
                classify_row_control(&edit, Tone::Value, "now"),
                RowControl::SegmentedEdit {
                    value: value.to_owned()
                }
            );
            assert_eq!(
                classify_row_control(value, Tone::Value, "now"),
                RowControl::Choice {
                    value: value.to_owned()
                }
            );
        }
        let hints = parse_hints("Left/Right preview   A/Enter keep   B/Esc cancel");
        assert_eq!(
            hints.iter().map(|h| h.action.as_str()).collect::<Vec<_>>(),
            ["Preview", "Keep", "Cancel"]
        );
    }

    #[test]
    fn the_screenshot_card_is_top_centered_premultiplied_and_has_no_controls() {
        let toast = Panel::screenshot("PHOTO SAVED", "Sunset Over Vice.png", "HDR", true);
        assert!(is_settings_menu(&toast));
        assert!(MenuModel::from_panel(&toast, TelemetrySnapshot::default()).is_none());
        assert!(!is_screenshot_toast(&sample_panel_picture_page()));
        for (w, h) in [
            (640, 360),
            (647, 2160),
            (1920, 1080),
            (3440, 1440),
            (3840, 2160),
        ] {
            let (pw, ph, pixels, layout) = paint_settings_panel_premul(&toast, w, h).unwrap();
            assert_eq!(pixels.len(), (pw * ph) as usize);
            assert!(layout.sliders.is_empty() && layout.tab_rects.is_empty());
            assert_eq!(layout.origin_x as u32, (w - pw) / 2);
            assert!(layout.origin_y > 0.0 && layout.origin_y < h as f32 * 0.1);
            assert!(pixels.iter().all(|&[r, g, b, a]| r.max(g).max(b) <= a));
            assert!(pixels.iter().any(|pixel| pixel[3] > 220));
            assert!(
                pixels[(pw * ph / 2) as usize..]
                    .iter()
                    .all(|&p| p == [0; 4])
            );
            let (sw, sh, rgb, _) = paint_settings_panel_solid(&toast, w, h).unwrap();
            assert!(sw <= w && sh < h / 2);
            assert_eq!(rgb.len(), (sw * sh) as usize);
        }
        assert!(paint_settings_panel_premul(&toast, 320, 180).is_none());
    }

    #[test]
    fn a_toast_that_ends_cannot_hide_f10_or_claim_an_open_menu() {
        use crate::overlay;
        let show = || Panel::try_show_screenshot("PHOTO SAVED", "Daredevil Circuit.png", "PNG", false);
        let active = show().expect("vacant middle slot");
        assert!(overlay::menu_shown());
        let panel = Panel::screenshot("PHOTO SAVED", "Daredevil Circuit.png", "PNG", false);
        let first = paint_settings_panel_premul(&panel, 1920, 1080).unwrap();
        let repaint = paint_settings_panel_premul(&panel, 1920, 1080).unwrap();
        assert_eq!(first.2, repaint.2);
        overlay::show(sample_panel_picture_page());
        drop(active);
        assert!(overlay::menu_shown());
        assert!(show().is_none());
        overlay::hide();
        drop(show().expect("menu closed"));
        assert!(!overlay::menu_shown());
        assert!(TOAST_CARD.lock().unwrap().is_none());

        let shot = Panel::try_show_screenshot(
            "PHOTO SAVED",
            r"Pictures\Grand Theft Auto VI\2026-12-22_08-48-50-011.png",
            "PNG",
            false,
        )
        .expect("vacant middle slot for screenshot toast");
        assert!(overlay::menu_shown());
        drop(shot);
        assert!(!overlay::menu_shown());
        assert!(TOAST_CARD.lock().unwrap().is_none());
    }

    #[test]
    fn screenshot_toast_renders_cleanly() {
        let toast = Panel::screenshot(
            "PHOTO SAVED",
            r"Pictures\Grand Theft Auto VI\2026-12-22_08-48-50-011.png",
            "HDR",
            true,
        );
        assert!(is_screenshot_toast(&toast));
        assert!(is_settings_menu(&toast));
        assert!(MenuModel::from_panel(&toast, TelemetrySnapshot::default()).is_none());
        let (pw, ph, pixels, layout) = paint_settings_panel_premul(&toast, 1920, 1080).unwrap();
        assert_eq!(pixels.len(), (pw * ph) as usize);
        assert_eq!(layout.origin_x as u32, (1920 - pw) / 2);
        assert!(pixels.iter().all(|&[r, g, b, a]| r.max(g).max(b) <= a));
        assert!(pixels.iter().any(|pixel| pixel[3] > 220));
    }
}
