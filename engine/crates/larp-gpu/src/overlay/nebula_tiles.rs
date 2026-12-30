// Nebula Engine Beta, GPL-3.0-or-later.
//! What F10 looks like: the whole picture, darkened, with a tile for every setting. What is on is blue. The large white one at the upper left is
//! the chosen setting: what it does, and all it can be, to click.
//!
//! [`super::nebula_menu`] says what there is to show ([`MenuModel`]); this file has where it goes ([`MenuLayout`]), paints it, and knows which
//! tile is beside which ([`beside`]). Lengths are for a picture of 1920x1080, in the middle of a wider or higher one.

use super::canvas::{Canvas, FontStyle, Rect, TextAlign};
use super::nebula_draw::{VERSION, emblem};
use super::nebula_fr::{self, pick, tr};
use super::nebula_menu::{HitTarget, MenuModel, MenuRowView, RowControl, SliderHitBox, compact_when, is_restart, tone_rgb};
use super::theme::{GlassTheme, blend, rgba};

pub(crate) const VISIBLE_ROWS: usize = 14;
/// The grid: six tiles across, three down. The large one has the place of four, at the upper left.
const LEFT: f32 = 120.0;
const TOP: f32 = 168.0;
const BESIDE_CARD: usize = 4;
const TILE: [f32; 2] = [266.0, 206.0];
const SPACE: f32 = 16.8;
const ROUND: f32 = 20.0;
const RIGHT: f32 = 1920.0 - LEFT;
const PAGES_Y: f32 = 104.0;
/// What the pages have beside the frame rate.
const TABS_WIDE: f32 = RIGHT - LEFT - 260.0;
/// From a tile's edge to what is in it, and the same in the large one.
const PAD: f32 = 22.0;
const CARD_PAD: f32 = 30.0;
/// The bar with what the chosen setting can be, from the large tile's bottom up.
const BAR: f32 = 54.0;
const ARROW: f32 = 40.0;
/// Where they need more than one line: how high each is, and what is between.
const LINE: f32 = 46.0;
const GAP: f32 = 8.0;
/// How much of the game the shade leaves.
const SHADE: f32 = 0.66;
const BLUE: [u8; 3] = [47, 107, 255];
const WHITE: [u8; 3] = [255; 3];

/// A way to go from one tile to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

/// The tile beside tile `at` of `all`. More than fit are shown fourteen at a time; past the first or the last it goes on at the other end.
pub fn beside(at: usize, all: usize, way: Way) -> usize {
    let all = all.max(1);
    let at = at.min(all - 1);
    let (page, on_page) = (at - at % VISIBLE_ROWS, at % VISIBLE_ROWS);
    let (row, column) = cell(on_page);
    let last = all - 1;
    match way {
        Way::Left => (at + all - 1) % all,
        Way::Right => (at + 1) % all,
        Way::Down if row < 2 && page + first_of(row + 1) <= last => (page + tile_at(row + 1, column)).min(last),
        Way::Down if page + VISIBLE_ROWS <= last => (page + VISIBLE_ROWS + tile_at(0, column)).min(last),
        Way::Down => 0,
        Way::Up if row > 0 => page + tile_at(row - 1, column),
        Way::Up if page > 0 => page - VISIBLE_ROWS + tile_at(2, column),
        Way::Up => last,
    }
}

/// The first one shown when `at` is chosen.
pub fn first_shown(at: usize) -> usize {
    at - at % VISIBLE_ROWS
}

/// Row and column of a tile. (The two columns at the left of the first two rows are the large one's.)
fn cell(i: usize) -> (usize, usize) {
    if i < 2 * BESIDE_CARD { (i / BESIDE_CARD, i % BESIDE_CARD + 2) } else { (2, i - 2 * BESIDE_CARD) }
}

fn first_of(row: usize) -> usize {
    row * BESIDE_CARD
}

fn tile_at(row: usize, column: usize) -> usize {
    first_of(row) + if row < 2 { column.saturating_sub(2) } else { column }
}

/// Something the chosen setting can be, to click: how many steps it is from the present one, and which of the list (none: an arrow).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ChoiceBox {
    rect: Rect,
    steps: i32,
    of: Option<usize>,
}

/// Where everything is, in the pixels of the canvas, and where that is in the picture.
#[derive(Debug, Clone, Default)]
pub(crate) struct MenuLayout {
    pub(crate) scale: f32,
    pub(crate) canvas_w: u32,
    pub(crate) canvas_h: u32,
    pub(crate) origin_x: f32,
    pub(crate) origin_y: f32,
    pub(crate) tab_rects: smallvec::SmallVec<[Rect; 16]>,
    pub(crate) row_rects: smallvec::SmallVec<[Rect; 16]>,
    pub(crate) sliders: smallvec::SmallVec<[SliderHitBox; 16]>,
    pub(super) choices: smallvec::SmallVec<[ChoiceBox; 16]>,
    pub(super) card: Rect,
    pub(super) chosen: Option<usize>,
    /// How far down the large tile its words may go.
    pub(super) words_to: f32,
    /// The size of the pages' names: smaller where all of them would run into the frame rate.
    pub(super) tab_size: f32,
}

impl MenuLayout {
    pub(crate) fn compute(model: &MenuModel, out_w: u32, out_h: u32) -> Option<Self> {
        if out_w < 640 || out_h < 360 {
            return None;
        }
        let scale = (out_w as f32 / 1920.0).min(out_h as f32 / 1080.0);
        let mut layout = Self { scale, canvas_w: out_w, canvas_h: out_h, ..Self::default() };
        let wides: smallvec::SmallVec<[f32; 16]> = model.tabs.iter().map(|name| layout.wide(FontStyle::UiSemi, 21.0, &tr(name)) + 48.0).collect();
        let all = wides.iter().sum::<f32>() + 8.0 * wides.len().saturating_sub(1) as f32;
        let small = (TABS_WIDE / all.max(1.0)).min(1.0);
        layout.tab_size = 21.0 * small;
        let mut x = LEFT;
        for wide in wides {
            layout.tab_rects.push(layout.part(x, PAGES_Y - 26.0, wide * small, 52.0));
            x += (wide + 8.0) * small;
        }
        let place = |row: usize, column: usize| (LEFT + column as f32 * (TILE[0] + SPACE), TOP + row as f32 * (TILE[1] + SPACE));
        for i in 0..model.rows.len().min(VISIBLE_ROWS) {
            let (row, column) = cell(i);
            let (x, y) = place(row, column);
            layout.row_rects.push(layout.part(x, y, TILE[0], TILE[1]));
        }
        let card = [2.0 * TILE[0] + SPACE, 2.0 * TILE[1] + SPACE];
        layout.card = layout.part(LEFT, TOP, card[0], card[1]);
        layout.chosen = model.rows.iter().take(VISIBLE_ROWS).position(|r| r.selected);
        let Some(chosen) = layout.chosen else { return Some(layout) };

        let (x, wide) = (LEFT + CARD_PAD, card[0] - 2.0 * CARD_PAD);
        let y = TOP + card[1] - CARD_PAD - BAR;
        layout.words_to = y;
        if let RowControl::Slider { start_col, end_col, reset_col, .. } = model.rows[chosen].control {
            let middle = y + BAR * 0.5;
            layout.sliders.push(SliderHitBox {
                row_index: chosen,
                row_rect: layout.part(LEFT, y - 6.0, card[0], BAR + 12.0),
                track_rect: layout.part(x + 112.0, middle - 3.0, wide - 112.0 - 96.0, 6.0),
                reset_rect: layout.part(x, middle - 20.0, 88.0, 40.0),
                start_col: f32::from(start_col),
                end_col: f32::from(end_col),
                reset_col: f32::from(reset_col),
            });
        } else if let Some(list) = model.choices.as_ref().filter(|l| l.at < l.texts.len()) {
            // As many beside each other as their words allow, in one line or up to three; arrows where there are still more.
            let count = list.texts.len();
            let widest = list.texts.iter().map(|t| layout.wide(FontStyle::UiSemi, 16.0, &choice(t))).fold(0.0, f32::max) + 24.0;
            let most = (2..=4).rev().find(|&n| wide / n as f32 >= widest).unwrap_or(2);
            if count > most && count <= 3 * most {
                let lines = count.div_ceil(most);
                let each = (wide - GAP * (most - 1) as f32) / most as f32;
                layout.words_to = y + BAR - lines as f32 * LINE - (lines - 1) as f32 * GAP;
                for of in 0..count {
                    let (x, y) = (x + (of % most) as f32 * (each + GAP), layout.words_to + (of / most) as f32 * (LINE + GAP));
                    layout.choices.push(ChoiceBox { rect: layout.part(x, y, each, LINE), steps: of as i32 - list.at as i32, of: Some(of) });
                }
                return Some(layout);
            }
            let shown = (2..=4).rev().find(|&n| (wide - 2.0 * ARROW) / n as f32 >= widest).unwrap_or(2);
            let shown = if count <= most { count } else { shown };
            let arrows = if count > shown { ARROW } else { 0.0 };
            let first = list.at.saturating_sub(shown / 2).min(count - shown);
            let each = (wide - 2.0 * arrows) / shown as f32;
            for i in 0..shown {
                let (of, rect) = (first + i, layout.part(x + arrows + each * i as f32, y, each, BAR));
                layout.choices.push(ChoiceBox { rect, steps: of as i32 - list.at as i32, of: Some(of) });
            }
            if arrows > 0.0 {
                layout.choices.push(ChoiceBox { rect: layout.part(x, y, arrows, BAR), steps: -1, of: None });
                layout.choices.push(ChoiceBox { rect: layout.part(x + wide - arrows, y, arrows, BAR), steps: 1, of: None });
            }
        }
        Some(layout)
    }

    fn x(&self, x: f32) -> f32 {
        (self.canvas_w as f32 - 1920.0 * self.scale) * 0.5 + x * self.scale
    }

    fn y(&self, y: f32) -> f32 {
        (self.canvas_h as f32 - 1080.0 * self.scale) * 0.5 + y * self.scale
    }

    fn part(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        // (On whole pixels, so that straight edges are sharp.)
        let (x0, y0) = (self.x(x).round(), self.y(y).round());
        Rect::new(x0, y0, self.x(x + w).round() - x0, (self.y(y + h).round() - y0).max(1.0))
    }

    fn wide(&self, style: FontStyle, size: f32, text: &str) -> f32 {
        Canvas::measure_text(style, size * self.scale, text).0 / self.scale
    }

    fn local(&self, (out_w, out_h): (u32, u32), [u, v]: [f32; 2]) -> (f32, f32) {
        (u * out_w as f32 - self.origin_x, v * out_h as f32 - self.origin_y)
    }

    /// The track with some room around it.
    fn on_track(&self, slider: &SliderHitBox, x: f32, y: f32) -> bool {
        let (t, side, high) = (slider.track_rect, 10.0 * self.scale, 22.0 * self.scale);
        Rect::new(t.x - side, t.center_y() - high, t.w + 2.0 * side, 2.0 * high).contains(x, y)
    }

    /// What of the menu is at a place of the picture (its parts, 0 to 1).
    pub(crate) fn hit_test(&self, out_w: u32, out_h: u32, cursor: [f32; 2]) -> Option<HitTarget> {
        let (x, y) = self.local((out_w, out_h), cursor);
        if let Some(page) = self.tab_rects.iter().position(|r| r.contains(x, y)) {
            return Some(HitTarget::Tab(page));
        }
        if let Some(choice) = self.choices.iter().find(|c| c.rect.contains(x, y)) {
            return Some(HitTarget::Choice(choice.steps));
        }
        for slider in &self.sliders {
            if slider.reset_rect.contains(x, y) {
                return Some(HitTarget::SliderReset(slider.row_index));
            }
            if self.on_track(slider, x, y) {
                return Some(HitTarget::SliderTrack(slider.row_index));
            }
        }
        self.row_rects.iter().position(|r| r.contains(x, y)).map(HitTarget::Row)
    }

    /// The place on the slider as a column of the panel's grid, which is what the menu reckons in: its track is `start_col..=end_col`, and
    /// the button for the usual value seven columns from `reset_col` on. While it is dragged the mouse may be anywhere.
    pub(crate) fn slider_column(&self, out_w: u32, out_h: u32, cursor: [f32; 2], dragging: bool) -> Option<f32> {
        let slider = self.sliders.first()?;
        let (x, y) = self.local((out_w, out_h), cursor);
        let along = (x - slider.track_rect.x) / slider.track_rect.w.max(1.0);
        let column = |t: f32| slider.start_col + t * (slider.end_col - slider.start_col);
        if dragging {
            return Some(column(along));
        }
        if slider.reset_rect.contains(x, y) {
            return Some(slider.reset_col + 2.0);
        }
        if self.on_track(slider, x, y) {
            return Some(column(along.clamp(0.0, 1.0)));
        }
        // Beside both.
        slider.row_rect.contains(x, y).then_some(slider.reset_col + 12.0)
    }
}

/// The menu for a picture of this size. `None`: that is too small for it.
#[cfg(test)]
pub(crate) fn render_menu(model: &MenuModel, out_w: u32, out_h: u32, theme: &GlassTheme) -> Option<(Canvas, MenuLayout)> {
    let layout = MenuLayout::compute(model, out_w, out_h)?;
    Some((paint_menu(model, &layout, theme), layout))
}

pub(super) fn paint_menu(model: &MenuModel, layout: &MenuLayout, theme: &GlassTheme) -> Canvas {
    let mut c = Canvas::new(layout.canvas_w, layout.canvas_h);
    let shade = theme.palette.bg.map(|v| (f32::from(v) * SHADE).round() as u8);
    c.pixels.fill([shade[0], shade[1], shade[2], (255.0 * SHADE).round() as u8]);
    let mut pen = Pen { c, l: layout, theme };
    let said = localized(model);
    pen.head(&said);
    for ((row, words), &rect) in model.rows.iter().zip(&said.rows).zip(&layout.row_rects) {
        pen.tile(row, words, rect);
    }
    if let Some(row) = layout.chosen {
        pen.card(&model.rows[row], &said, row);
    }
    pen.foot(&said);
    pen.c
}

struct Pen<'a> {
    c: Canvas,
    l: &'a MenuLayout,
    theme: &'a GlassTheme,
}

impl Pen<'_> {
    /// Text with its middle at the height `y`; how wide it is.
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, x: f32, y: f32, style: FontStyle, size: f32, rgb: [u8; 3], align: TextAlign, text: &str) -> f32 {
        let (l, size) = (self.l, size * self.l.scale);
        let high = Canvas::measure_text(style, size, text).1;
        self.c.draw_text(l.x(x), l.y(y) - high * 0.5, style, size, rgba(rgb, 255), align, text) / l.scale
    }

    /// From the left, cut where it gets longer than `room`.
    fn cut(&mut self, x: f32, y: f32, room: f32, style: FontStyle, size: f32, rgb: [u8; 3], text: &str) -> f32 {
        let (l, size) = (self.l, size * self.l.scale);
        let high = Canvas::measure_text(style, size, text).1;
        self.c.draw_text_ellipsis(l.x(x), l.y(y) - high * 0.5, room * l.scale, style, size, rgba(rgb, 255), text) / l.scale
    }

    /// Lines of text from `y` down, `high` each; where the next begins.
    #[allow(clippy::too_many_arguments)]
    fn lines(&mut self, x: f32, y: f32, room: f32, most: usize, style: FontStyle, [size, high]: [f32; 2], rgb: [u8; 3], text: &str) -> f32 {
        let s = self.l.scale;
        let lines = keep_marks(Canvas::wrap_text(style, size * s, text, room * s, most));
        for (i, line) in lines.iter().enumerate() {
            self.text(x, y + high * (i as f32 + 0.5), style, size, rgb, TextAlign::Left, line);
        }
        y + high * lines.len() as f32
    }

    /// A rounded slab that nothing shows through. (Its corners alone have pixels to reckon.)
    fn slab(&mut self, r: Rect, round: f32, rgb: [u8; 3]) {
        let round = (round * self.l.scale).ceil().min((r.h * 0.5).floor()).max(0.0);
        for (y, h) in [(r.y, round), (r.bottom() - round, round)] {
            self.c.push_clip(Rect::new(r.x, y, r.w, h));
            self.c.fill_rounded_rect(r, round, rgba(rgb, 255));
            self.c.pop_clip();
        }
        let (w, h) = (self.c.width as usize, self.c.height);
        let (x0, x1) = (r.x.max(0.0) as usize, (r.right().max(0.0) as usize).min(w));
        for y in (r.y + round).max(0.0) as u32..((r.bottom() - round).max(0.0) as u32).min(h) {
            self.c.pixels[y as usize * w + x0..y as usize * w + x1].fill([rgb[0], rgb[1], rgb[2], 255]);
        }
    }

    /// A tile's ground and the ink on it.
    fn inks(&self, on: bool) -> ([u8; 3], [u8; 3], [u8; 3]) {
        let p = &self.theme.palette;
        if on { (BLUE, WHITE, blend(WHITE, BLUE, 0.16)) } else { (blend(p.bg_elevated, p.fg, 0.05), p.fg, blend(p.fg, p.bg, 0.24)) }
    }

    fn head(&mut self, model: &MenuModel) {
        let (p, s) = (&self.theme.palette, self.l.scale);
        for (i, (name, &rect)) in model.tabs.iter().zip(&self.l.tab_rects).enumerate() {
            let open = i == model.active_tab;
            if open {
                self.slab(rect, 26.0, p.fg);
            }
            let (style, rgb) = if open { (FontStyle::UiSemi, p.bg) } else { (FontStyle::Ui, blend(p.fg, p.bg, 0.2)) };
            let size = self.l.tab_size * s;
            let high = Canvas::measure_text(style, size, name).1;
            self.c.draw_text(rect.x + rect.w * 0.5, rect.center_y() - high * 0.5, style, size, rgba(rgb, 255), TextAlign::Center, name);
        }
        let t = &model.telemetry;
        let label = t.frame_ms.map_or_else(|| "FPS".to_owned(), |ms| format!("FPS   {ms:.1} ms"));
        let wide = self.text(RIGHT, PAGES_Y + 5.0, FontStyle::Ui, 18.0, blend(p.fg, p.bg, 0.2), TextAlign::Right, &label);
        let rate = t.fps.map_or_else(|| "--".to_owned(), |v| format!("{v:.0}"));
        self.text(RIGHT - wide - 10.0, PAGES_Y, FontStyle::UiSemi, 42.0, p.fg, TextAlign::Right, &rate);
    }

    fn tile(&mut self, row: &MenuRowView, words: &MenuRowView, rect: Rect) {
        let l = self.l;
        let on = is_on(&row.control);
        let (ground, ink, soft) = self.inks(on);
        if row.selected {
            // A frame, with a little of the shade between.
            let grown = |by: f32| Rect::new(rect.x - by, rect.y - by, rect.w + 2.0 * by, rect.h + 2.0 * by);
            let [out, inner] = [7.0, 3.5].map(|v: f32| (v * l.scale).round().max(1.0));
            self.slab(grown(out), ROUND + 7.0, self.theme.palette.fg);
            self.slab(grown(inner.min(out - 1.0)), ROUND + 3.5, self.theme.palette.bg);
        }
        self.slab(rect, ROUND, ground);
        let (x, y) = (1920.0 * 0.5 + (rect.x - l.canvas_w as f32 * 0.5) / l.scale, 540.0 + (rect.y - l.canvas_h as f32 * 0.5) / l.scale);
        self.icon(&row.label, x + TILE[0] - PAD - 32.0, y + PAD, 32.0, ink);
        self.lines(x + PAD, y + PAD - 2.0, TILE[0] - 2.0 * PAD - 44.0, 3, FontStyle::Ui, [17.5, 23.0], soft, &words.label);

        let (when, late) = compact_when(&row.when_text, row.when_tone, self.theme);
        let mut bottom = y + TILE[1] - PAD;
        let note = match when {
            "restart" => Some(pick("au redémarrage", "after a restart")),
            "env" => Some(pick("réglé par le launcher", "set by the launcher")),
            _ => None,
        };
        let is_usual = match &row.control {
            RowControl::Choice { value } | RowControl::SegmentedEdit { value } => usual(value).is_some(),
            _ => false,
        };
        let (note, late) = if note.is_none() && is_usual { (Some(pick("par défaut", "default")), soft) } else { (note, late) };
        if let Some(note) = note {
            let rgb = if on { WHITE } else { late };
            self.cut(x + PAD, bottom - 8.0, TILE[0] - 2.0 * PAD, FontStyle::Ui, 14.0, rgb, note);
            bottom -= 23.0;
        }
        let (room, value) = (TILE[0] - 2.0 * PAD, said(&words.control));
        let size = [26.0, 22.0, 19.0].into_iter().find(|&size| l.wide(FontStyle::UiSemi, size, value) <= room).unwrap_or(17.0);
        self.cut(x + PAD, bottom - 14.0, room, FontStyle::UiSemi, size, ink, value);
    }

    /// The chosen setting, in black on white: its name, what it does, and all it can be.
    fn card(&mut self, row: &MenuRowView, model: &MenuModel, at: usize) {
        let (l, theme, words) = (self.l, self.theme, &model.rows[at]);
        let (ground, ink) = (theme.palette.fg, theme.palette.bg);
        self.slab(l.card, ROUND + 4.0, ground);
        let (x, wide) = (LEFT + CARD_PAD, 2.0 * TILE[0] + SPACE - 2.0 * CARD_PAD);
        self.icon(&row.label, x + wide - 44.0, TOP + CARD_PAD, 44.0, ink);
        let size = if l.wide(FontStyle::UiSemi, 38.0, &words.label) <= wide - 60.0 { 38.0 } else { 30.0 };
        let y = self.lines(x, TOP + CARD_PAD - 4.0, wide - 60.0, 2, FontStyle::UiSemi, [size, size * 1.25], ink, &words.label);
        let bar = l.words_to;
        // (How many lines there is room for.)
        let most = ((bar - y - 44.0) / 26.0).max(1.0) as usize;
        let y = self.lines(x, y + 12.0, wide, most.min(6), FontStyle::Ui, [18.0, 26.0], blend(ink, ground, 0.14), &model.selected_about);
        let (when, _) = compact_when(&row.when_text, row.when_tone, theme);
        let effect = match when {
            "restart" => pick("Change au prochain démarrage du jeu.", "Changes at the game's next start."),
            _ => &model.selected_effect,
        };
        let left = ((bar - y - 14.0) / 22.0).max(0.0) as usize;
        self.lines(x, y + 6.0, wide, left.min(2), FontStyle::Ui, [15.0, 22.0], blend(ink, ground, 0.36), effect);

        if let (RowControl::Slider { fraction, reset_enabled, value_text, .. }, Some(hit)) = (&words.control, l.sliders.first()) {
            self.slider(hit, *fraction, *reset_enabled, x + wide, value_text);
        } else if let (Some(list), false) = (&model.choices, l.choices.is_empty()) {
            self.choices(&list.texts, list.at);
        } else {
            self.cut(x, bar + BAR * 0.5, wide, FontStyle::UiSemi, 27.0, ink, said(&words.control));
        }
    }

    fn choices(&mut self, texts: &[String], at: usize) {
        let (l, s) = (self.l, self.l.scale);
        let (ground, ink) = (self.theme.palette.fg, self.theme.palette.bg);
        let (Some(first), Some(last)) = (l.choices.iter().map(|c| c.rect.x).reduce(f32::min), l.choices.iter().map(|c| c.rect.right()).reduce(f32::max)) else {
            return;
        };
        let bar = l.choices[0].rect;
        let one_line = l.choices.iter().all(|c| c.rect.y == bar.y);
        if one_line {
            self.slab(Rect::new(first, bar.y, last - first, bar.h), 14.0, blend(ground, ink, 0.09));
        }
        for choice in &l.choices {
            let r = choice.rect;
            let Some(of) = choice.of else {
                self.c.draw_chevron(r.x + r.w * 0.5, r.center_y(), 15.0 * s, choice.steps > 0, 2.4 * s, rgba(ink, 255));
                continue;
            };
            let rgb = if of == at {
                let by = if one_line { (5.0 * s).round() } else { 0.0 };
                self.slab(Rect::new(r.x + by, r.y + by, r.w - 2.0 * by, r.h - 2.0 * by), 10.0, BLUE);
                WHITE
            } else {
                if !one_line {
                    self.slab(r, 10.0, blend(ground, ink, 0.09));
                }
                ink
            };
            let (style, size) = (FontStyle::UiSemi, 16.0 * s);
            let (wide, high) = Canvas::measure_text(style, size, &texts[of]);
            let room = r.w - 16.0 * s;
            let x = r.x + (r.w - wide.min(room)) * 0.5;
            self.c.draw_text_ellipsis(x, r.center_y() - high * 0.5, room, style, size, rgba(rgb, 255), &texts[of]);
        }
    }

    fn slider(&mut self, hit: &SliderHitBox, fraction: f32, can_reset: bool, right: f32, value: &str) {
        let (s, track) = (self.l.scale, hit.track_rect);
        let (ground, ink) = (self.theme.palette.fg, self.theme.palette.bg);
        self.slab(track, 3.0, blend(ground, ink, 0.18));
        let (x, y) = (track.x + track.w * fraction.clamp(0.0, 1.0), track.center_y());
        self.slab(Rect::new(track.x, track.y, (x - track.x).round(), track.h), 3.0, BLUE);
        self.c.fill_circle(x, y, 14.0 * s, rgba(BLUE, 255));
        self.c.fill_circle(x, y, 6.0 * s, rgba(ground, 255));
        let bar = TOP + 2.0 * TILE[1] + SPACE - CARD_PAD - BAR * 0.5;
        self.text(right, bar, FontStyle::UiSemi, 25.0, ink, TextAlign::Right, value);
        let button = hit.reset_rect;
        self.slab(button, 12.0, blend(ground, ink, 0.09));
        let (word, rgb) = (pick("Défaut", "Reset"), if can_reset { ink } else { blend(ink, ground, 0.5) });
        let high = Canvas::measure_text(FontStyle::Ui, 16.0 * s, word).1;
        self.c.draw_text(button.x + button.w * 0.5, button.center_y() - high * 0.5, FontStyle::Ui, 16.0 * s, rgba(rgb, 255), TextAlign::Center, word);
    }

    /// Under the tiles: what the engine has to say, what holds the frame rate back, the card's figures, and the keys.
    fn foot(&mut self, model: &MenuModel) {
        let (theme, t) = (self.theme, &model.telemetry);
        let p = &theme.palette;
        let soft = blend(p.fg, p.bg, 0.24);
        let y = TOP + 3.0 * TILE[1] + 2.0 * SPACE;

        let place = format!("{} / {}", model.cursor_one_based, model.total_items);
        let wide = self.text(RIGHT, y + 38.0, FontStyle::UiSemi, 17.0, p.fg, TextAlign::Right, &place);
        let pages = model.total_items.div_ceil(VISIBLE_ROWS);
        if pages > 1 {
            for i in 0..pages {
                let x = RIGHT - wide - 22.0 - 18.0 * (pages - 1 - i) as f32;
                let rgb = if i == model.cursor_one_based.saturating_sub(1) / VISIBLE_ROWS { p.fg } else { blend(p.fg, p.bg, 0.6) };
                let l = self.l;
                self.c.fill_circle(l.x(x), l.y(y + 39.0), 5.0 * l.scale, rgba(rgb, 255));
            }
        }

        let room = RIGHT - LEFT - 260.0;
        let mut line = y + 38.0;
        let limits = tr(&model.limiter_text).replace(" - ", " : ");
        if !limits.trim().is_empty() {
            let l = self.l;
            self.c.fill_circle(l.x(LEFT + 5.0), l.y(line + 1.0), 5.0 * l.scale, rgba(tone_rgb(model.limiter_tone, theme), 255));
            self.cut(LEFT + 22.0, line, room, FontStyle::Ui, 18.0, p.fg, &limits);
            line += 32.0;
        }
        let note = tr(&model.status_note).into_owned();
        if !note.trim().is_empty() {
            // (A choice that waits for a restart is not running yet.)
            let rgb = if is_restart(&model.status_note) { p.warn } else { soft };
            self.lines(LEFT, line - 12.0, room, 2, FontStyle::Ui, [16.5, 24.0], rgb, &note);
        }

        let mut x = LEFT;
        for hint in &model.hints {
            let cap = self.l.wide(FontStyle::UiSemi, 15.0, &hint.key) + 22.0;
            self.slab(self.l.part(x, 1003.0, cap, 32.0), 9.0, blend(p.bg_elevated, p.fg, 0.10));
            self.text(x + cap * 0.5, 1019.0, FontStyle::UiSemi, 15.0, p.fg, TextAlign::Center, &hint.key);
            x += cap + 10.0;
            x += self.text(x, 1019.0, FontStyle::Ui, 16.0, soft, TextAlign::Left, &hint.action) + 28.0;
        }

        let wide = self.text(RIGHT, 1020.0, FontStyle::Ui, 15.0, soft, TextAlign::Right, VERSION);
        let name = self.text(RIGHT - wide - 9.0, 1019.0, FontStyle::UiSemi, 19.0, p.fg, TextAlign::Right, "Nebula");
        let mark = self.l.part(RIGHT - wide - name - 47.0, 1005.0, 28.0, 28.0);
        emblem(&mut self.c, mark, theme);
        let mut facts = Vec::new();
        facts.extend(t.gpu_busy.map(|v| format!("{} {v:.0} %", pick("Carte", "GPU"))));
        if let (Some(used), Some(all)) = (t.vram_used_gb, t.vram_budget_gb) {
            facts.push(format!("VRAM {used:.1}/{all:.1} {}", pick("Go", "GB")));
        }
        facts.extend([&t.output_label, &t.upscaler_badge, &t.fg_badge, &t.rt_badge, &t.hdr_badge].into_iter().flatten().cloned());
        let facts = facts.join("  \u{00B7}  ");
        self.text(RIGHT, y + 70.0, FontStyle::Ui, 15.0, soft, TextAlign::Right, &facts);
    }

    /// The setting's sign, in lines: `x`, `y` its upper left corner.
    fn icon(&mut self, label: &str, x: f32, y: f32, size: f32, rgb: [u8; 3]) {
        let l = self.l;
        let (lines, rounds) = sign(label);
        let (unit, thick) = (size / 24.0, (size / 24.0 * 1.7 * l.scale).max(1.0));
        let at = |(px, py): (f32, f32)| (l.x(x + px * unit), l.y(y + py * unit));
        for line in lines {
            for two in line.windows(2) {
                let ((x0, y0), (x1, y1)) = (at(two[0]), at(two[1]));
                self.c.fill_line_aa(x0, y0, x1, y1, thick, rgba(rgb, 255));
            }
        }
        for &(cx, cy, radius) in rounds {
            let (cx, cy) = at((cx, cy));
            self.c.stroke_circle(cx, cy, radius * unit * l.scale, thick, rgba(rgb, 255));
        }
    }
}

type Lines = &'static [&'static [(f32, f32)]];
type Rounds = &'static [(f32, f32, f32)];

/// A sign for a setting, by its (English) name, in a square of 24: lines and circles.
fn sign(label: &str) -> (Lines, Rounds) {
    const SCREEN: (Lines, Rounds) = (&[&[(3., 4.), (21., 4.), (21., 16.), (3., 16.), (3., 4.)], &[(12., 16.), (12., 20.)], &[(8., 20.), (16., 20.)]], &[]);
    const SPEED: (Lines, Rounds) = (&[&[(4., 19.), (2.6, 15.), (3., 11.), (5.2, 7.3), (8.6, 5.), (12., 4.4), (15.4, 5.), (18.8, 7.3), (21., 11.), (21.4, 15.), (20., 19.)], &[(12., 14.), (16., 9.)]], &[(12., 14., 1.2)]);
    const GEM: (Lines, Rounds) = (&[&[(7., 4.), (17., 4.), (21., 10.), (12., 21.), (3., 10.), (7., 4.)], &[(3., 10.), (21., 10.)], &[(12., 4.), (9., 10.), (12., 21.), (15., 10.), (12., 4.)]], &[]);
    const GROW: (Lines, Rounds) = (&[&[(4., 20.), (20., 4.)], &[(13., 4.), (20., 4.), (20., 11.)], &[(4., 13.), (4., 20.), (11., 20.)]], &[]);
    const RAYS: (Lines, Rounds) = (&[&[(2., 5.), (9., 18.), (21., 6.)], &[(16., 6.), (21., 6.), (21., 11.)], &[(3., 20.), (21., 20.)]], &[]);
    const CHIP: (Lines, Rounds) = (&[&[(6., 6.), (18., 6.), (18., 18.), (6., 18.), (6., 6.)], &[(9., 2.), (9., 6.)], &[(15., 2.), (15., 6.)], &[(9., 18.), (9., 22.)], &[(15., 18.), (15., 22.)], &[(2., 9.), (6., 9.)], &[(2., 15.), (6., 15.)], &[(18., 9.), (22., 9.)], &[(18., 15.), (22., 15.)]], &[]);
    const FRAMES: (Lines, Rounds) = (&[&[(3., 8.), (15., 8.), (15., 20.), (3., 20.), (3., 8.)], &[(8., 8.), (8., 3.), (21., 3.), (21., 16.), (15., 16.)]], &[]);
    const BOLT: (Lines, Rounds) = (&[&[(13., 2.), (5., 14.), (11., 14.), (10., 22.), (19., 10.), (13., 10.), (13., 2.)]], &[]);
    const EYE: (Lines, Rounds) = (&[&[(2., 12.), (5., 8.4), (8.4, 6.2), (12., 5.5), (15.6, 6.2), (19., 8.4), (22., 12.), (19., 15.6), (15.6, 17.8), (12., 18.5), (8.4, 17.8), (5., 15.6), (2., 12.)]], &[(12., 12., 3.)]);
    const WEAVE: (Lines, Rounds) = (&[&[(3., 3.), (21., 3.), (21., 21.), (3., 21.), (3., 3.)], &[(3., 9.), (21., 9.)], &[(3., 15.), (21., 15.)], &[(9., 3.), (9., 21.)], &[(15., 3.), (15., 21.)]], &[]);
    const EDGE: (Lines, Rounds) = (&[&[(12., 3.), (21.5, 20.), (2.5, 20.), (12., 3.)], &[(12., 3.), (12., 20.)]], &[]);
    const DROP: (Lines, Rounds) = (&[&[(12., 3.), (7., 9.5), (5.2, 14.), (6., 17.6), (8.6, 20.2), (12., 21.), (15.4, 20.2), (18., 17.6), (18.8, 14.), (17., 9.5), (12., 3.)]], &[]);
    const SUN: (Lines, Rounds) = (&[&[(12., 1.5), (12., 4.)], &[(12., 20.), (12., 22.5)], &[(1.5, 12.), (4., 12.)], &[(20., 12.), (22.5, 12.)], &[(4.6, 4.6), (6.3, 6.3)], &[(17.7, 17.7), (19.4, 19.4)], &[(4.6, 19.4), (6.3, 17.7)], &[(17.7, 6.3), (19.4, 4.6)]], &[(12., 12., 4.6)]);
    const CROWD: (Lines, Rounds) = (&[&[(2., 20.), (3., 16.), (6., 14.), (9., 13.6), (12., 14.), (15., 16.), (16., 20.)], &[(18., 14.), (20.6, 16.), (22., 20.)]], &[(9., 8., 3.5), (17., 8.5, 2.6)]);
    const PAD_: (Lines, Rounds) = (&[&[(7., 6.), (17., 6.), (20., 8.), (22., 16.), (20.5, 19.), (18., 18.5), (15.5, 15.), (8.5, 15.), (6., 18.5), (3.5, 19.), (2., 16.), (4., 8.), (7., 6.)], &[(6., 10.5), (10., 10.5)], &[(8., 8.5), (8., 12.5)]], &[(16., 10.5, 1.4)]);
    const KEY: (Lines, Rounds) = (&[&[(5., 3.), (19., 3.), (21., 5.), (21., 19.), (19., 21.), (5., 21.), (3., 19.), (3., 5.), (5., 3.)], &[(8., 16.), (16., 16.)]], &[]);
    const SOUND: (Lines, Rounds) = (&[&[(3., 9.), (7., 9.), (12., 4.), (12., 20.), (7., 15.), (3., 15.), (3., 9.)], &[(16., 8.5), (17.6, 12.), (16., 15.5)], &[(19., 5.5), (21.6, 12.), (19., 18.5)]], &[]);
    const DOOR: (Lines, Rounds) = (&[&[(13., 3.), (4., 3.), (4., 21.), (13., 21.)], &[(9., 12.), (21., 12.)], &[(16., 7.), (21., 12.), (16., 17.)]], &[]);
    const DIALS: (Lines, Rounds) = (&[&[(3., 7.), (12., 7.)], &[(18., 7.), (21., 7.)], &[(3., 17.), (6., 17.)], &[(12., 17.), (21., 17.)]], &[(15., 7., 3.), (9., 17., 3.)]);
    // The first word found counts.
    const BY_WORD: &[(&str, (Lines, Rounds))] = &[
        ("exit", DOOR), ("reset", DIALS), ("volumetric", SUN), ("volume", SOUND), ("audio", SOUND), ("speaker", SOUND),
        ("controller", PAD_), ("dualsense", PAD_), ("playstation", PAD_), ("button", PAD_), ("vibration", PAD_), ("trigger", PAD_),
        ("neural", CHIP), ("nr ", CHIP), ("cpu", CHIP), ("vram", CHIP), ("heap", CHIP),
        ("frame gen", FRAMES), ("generation", FRAMES), ("motion", FRAMES),
        ("frame-rate", SPEED), ("frame rate", SPEED), ("sync", SPEED), ("performance", SPEED), ("alert", SPEED), ("f9", SPEED), ("panel", SPEED),
        ("reflex", BOLT), ("warp", BOLT), ("sprint", BOLT),
        ("lod", WEAVE), ("texture", WEAVE), ("sharp", EDGE), ("geometry", WEAVE), ("anisotrop", WEAVE),
        ("reflection", DROP), ("water", DROP), ("rain", DROP), ("weather", DROP), ("fog", DROP), ("mirror", DROP),
        ("hdr", SUN), ("exposure", SUN), ("bright", SUN), ("light", SUN), ("gamma", SUN), ("illumination", SUN), ("color", SUN), ("yellow", SUN), ("haze", SUN), ("flare", SUN), ("dark", SUN),
        ("ray", RAYS), ("rr ", RAYS), (" rt", RAYS), ("path", RAYS), ("shadow", RAYS), ("occlusion", RAYS),
        ("pedestrian", CROWD), ("crowd", CROWD), ("density", CROWD), ("traffic", CROWD), ("population", CROWD),
        ("upscaler", GEM), ("dlss", GEM), ("fsr", GEM), ("xess", GEM),
        ("person", EYE), ("field", EYE), ("fov", EYE), ("vignette", EYE), ("camera", EYE), ("sensitivity", EYE), ("aim", EYE), ("lens", EYE),
        ("scal", GROW), ("resolution", GROW), ("size", GROW),
        ("display", SCREEN), ("window", SCREEN), ("screen", SCREEN), ("hud", SCREEN),
        ("invert", KEY), ("keyboard", KEY), ("driving", KEY), ("actions", KEY), ("wheel", KEY),
    ];
    let name = format!(" {} ", label.to_ascii_lowercase());
    BY_WORD.iter().find(|(word, _)| name.contains(word)).map_or(DIALS, |(_, sign)| *sign)
}

/// Whether a setting (in English) is something that is switched on, and is.
fn is_on(control: &RowControl) -> bool {
    match control {
        RowControl::Toggle { on, .. } => *on,
        RowControl::Choice { value } | RowControl::SegmentedEdit { value } | RowControl::EnvLocked { value } => {
            let value = value.trim().to_ascii_lowercase();
            let value = usual(&value).unwrap_or(&value);
            let times = value.strip_suffix('x').is_some_and(|n| n.parse::<u8>().is_ok_and(|n| n > 1));
            times || value.starts_with("on ") || matches!(value, "on" | "enabled" | "saved on" | "lite" | "full" | "hdr10" | "renodx hdr" | "always")
        }
        RowControl::Slider { .. } | RowControl::RebindListening { .. } => false,
    }
}

/// What a "default (this)" is, where it is one.
fn usual(value: &str) -> Option<&str> {
    ["default (", "title ("].iter().find_map(|b| value.strip_prefix(b)).and_then(|v| v.strip_suffix(')'))
}

/// The first words of a value with an explanation behind it ("m, k on RTX 20 and 30").
fn short(value: &str) -> &str {
    let end = [", ", " where ", " on "].iter().filter_map(|m| value.find(m)).min().unwrap_or(value.len());
    &value[..end]
}

fn capital(text: &str) -> String {
    let mut all = text.chars();
    all.next().map_or_else(String::new, |first| first.to_uppercase().chain(all).collect())
}

/// Something a setting can be, for its button.
fn choice(text: &str) -> String {
    let Some(value) = usual(text) else { return capital(&tr(text)) };
    let name = if text.starts_with("title") { pick("Du jeu", "Title") } else { pick("Défaut", "Default") };
    let value = tr(short(value));
    format!("{name} ({})", if value.len() == 1 { capital(&value) } else { value.into_owned() })
}

/// The words of a control, in the player's language.
fn said(control: &RowControl) -> &str {
    match control {
        RowControl::Choice { value } | RowControl::SegmentedEdit { value } | RowControl::EnvLocked { value } => value,
        RowControl::RebindListening { prompt } => prompt,
        RowControl::Slider { value_text, .. } => value_text,
        RowControl::Toggle { on: true, .. } => pick("Oui", "On"),
        RowControl::Toggle { on: false, .. } => pick("Non", "Off"),
    }
}

/// French has a space before these marks, and none of them may begin a line: the word before goes with it.
fn keep_marks(mut lines: Vec<String>) -> Vec<String> {
    for i in 1..lines.len() {
        if lines[i].starts_with([':', ';', '!', '?'])
            && let Some((before, word)) = lines[i - 1].rsplit_once(' ')
        {
            let (before, moved) = (before.to_owned(), format!("{word} {}", lines[i]));
            (lines[i - 1], lines[i]) = (before, moved);
        }
    }
    lines
}

/// The model in the player's language.
fn localized(model: &MenuModel) -> MenuModel {
    let mut m = model.clone();
    let chosen = m.selected_row().map(|r| r.label.clone()).unwrap_or_default();
    m.selected_about = nebula_fr::about(&chosen, &m.selected_about).to_owned();
    m.tabs.iter_mut().chain([&mut m.page_subtitle, &mut m.selected_effect]).for_each(|text| *text = tr(text).into_owned());
    m.hints.iter_mut().flat_map(|h| [&mut h.key, &mut h.action]).for_each(|text| *text = tr(text).into_owned());
    m.tabs.iter_mut().for_each(|text| *text = capital(text));
    if let Some(list) = &mut m.choices {
        list.texts.iter_mut().for_each(|text| *text = choice(text));
    }
    for row in &mut m.rows {
        row.label = nebula_fr::label(&row.label).to_owned();
        match &mut row.control {
            RowControl::Choice { value: text }
            | RowControl::SegmentedEdit { value: text }
            | RowControl::EnvLocked { value: text } => *text = capital(&tr(usual(text).map_or(text.as_str(), short))),
            RowControl::RebindListening { prompt: text } => *text = tr(text).into_owned(),
            RowControl::Slider { value_text, .. } => *value_text = value_text.replace(" deg", "\u{B0}"),
            RowControl::Toggle { .. } => {}
        }
    }
    m
}

#[cfg(test)]
#[path = "nebula_tiles_tests.rs"]
mod tests;
