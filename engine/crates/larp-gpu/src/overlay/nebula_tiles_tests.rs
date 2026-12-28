use super::super::nebula_menu::tests::{sample_panel_picture_page, sample_telemetry};
use super::super::nebula_menu::{Choices, encode_png_rgb};
use super::super::theme::OverlayPalette;
use super::*;

fn sample() -> MenuModel {
    MenuModel::from_panel(&sample_panel_picture_page(), sample_telemetry()).unwrap()
}

/// The same with another setting chosen: a slider, or one of a list of this many.
fn chosen(at: usize, list: Option<(usize, usize)>) -> MenuModel {
    let mut model = sample();
    let slider = model.rows.iter().find(|r| matches!(r.control, RowControl::Slider { .. })).unwrap().control.clone();
    model.rows.iter_mut().enumerate().for_each(|(i, r)| r.selected = i == at);
    model.rows[at].control = if list.is_some() { RowControl::Choice { value: "quality".into() } } else { slider };
    model.choices = list.map(|(count, at)| Choices { texts: (0..count).map(|i| format!("choice {i}")).collect(), at });
    model
}

const SIZES: [(u32, u32); 8] = [(640, 360), (1280, 720), (1280, 1024), (1920, 1080), (1920, 1200), (2560, 1440), (3440, 1440), (3840, 2160)];

#[test]
fn everything_is_in_the_picture_and_nothing_overlaps() {
    for out in SIZES {
        for list in [None, Some((2, 1)), Some((4, 0)), Some((9, 8)), Some((23, 22))] {
            let l = MenuLayout::compute(&chosen(9, list), out.0, out.1).unwrap();
            assert_eq!((l.canvas_w, l.canvas_h, l.origin_x, l.origin_y), (out.0, out.1, 0.0, 0.0));
            assert_eq!((l.tab_rects.len(), l.row_rects.len()), (4, 14));
            let within = |a: &Rect, b: &Rect| a.x >= b.x - 0.5 && a.right() <= b.right() + 0.5 && a.y >= b.y - 0.5 && a.bottom() <= b.bottom() + 0.5;
            let picture = Rect::new(0.0, 0.0, out.0 as f32, out.1 as f32);
            let all: Vec<_> = l.tab_rects.iter().chain(&l.row_rects).chain([&l.card]).collect();
            assert!(all.iter().all(|r| within(r, &picture)), "{out:?}");
            let apart = |a: &Rect, b: &Rect| a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y;
            assert!((0..all.len()).all(|i| (0..i).all(|j| apart(all[i], all[j]))), "{out:?}");
            assert!(l.choices.iter().all(|c| within(&c.rect, &l.card)));
            assert!((0..l.choices.len()).all(|i| (0..i).all(|j| apart(&l.choices[i].rect, &l.choices[j].rect))), "{out:?}");
            assert!(l.sliders.iter().all(|s| within(&s.track_rect, &l.card) && within(&s.reset_rect, &l.card) && s.reset_rect.right() < s.track_rect.x));
            assert_eq!(l.choices.iter().filter(|c| c.steps == 0).count(), usize::from(list.is_some()));
        }
    }
    assert!(MenuLayout::compute(&sample(), 320, 200).is_none());
}

#[test]
fn a_click_finds_what_is_painted_there() {
    for out in SIZES {
        let find = |l: &MenuLayout, r: &Rect| l.hit_test(out.0, out.1, [(r.x + r.w * 0.5) / out.0 as f32, r.center_y() / out.1 as f32]);
        let l = MenuLayout::compute(&chosen(9, Some((23, 11))), out.0, out.1).unwrap();
        l.tab_rects.iter().enumerate().for_each(|(i, r)| assert_eq!(find(&l, r), Some(HitTarget::Tab(i))));
        l.row_rects.iter().enumerate().for_each(|(i, r)| assert_eq!(find(&l, r), Some(HitTarget::Row(i))));
        for c in &l.choices {
            assert_eq!(find(&l, &c.rect), Some(HitTarget::Choice(c.steps)));
        }
        assert_eq!(l.hit_test(out.0, out.1, [0.01, 0.5]), None);

        let l = MenuLayout::compute(&chosen(9, None), out.0, out.1).unwrap();
        let s = l.sliders[0];
        assert_eq!(find(&l, &s.track_rect), Some(HitTarget::SliderTrack(9)));
        assert_eq!(find(&l, &s.reset_rect), Some(HitTarget::SliderReset(9)));
        let column = |x: f32, y: f32, dragging| l.slider_column(out.0, out.1, [x / out.0 as f32, y / out.1 as f32], dragging);
        let y = s.track_rect.center_y();
        assert!((column(s.track_rect.x, y, false).unwrap() - 34.0).abs() < 0.05);
        assert!((column(s.track_rect.right(), y, false).unwrap() - 57.0).abs() < 0.05);
        assert!((60.0..67.0).contains(&column(s.reset_rect.x + 2.0, y, false).unwrap()));
        assert_eq!(column(s.track_rect.x, 1.0, false), None);
        assert!((column(s.track_rect.x, 1.0, true).unwrap() - 34.0).abs() < 0.05);
    }
}

#[test]
fn the_arrows_go_to_the_tile_that_is_there() {
    use Way::{Down, Left, Right, Up};
    // Beside the large tile there are four in a row, under it six.
    assert_eq!((beside(0, 14, Down), beside(4, 14, Down), beside(7, 14, Down)), (4, 10, 13));
    assert_eq!((beside(10, 14, Up), beside(4, 14, Up), beside(8, 14, Up)), (4, 0, 4));
    assert_eq!((beside(3, 14, Right), beside(13, 14, Right), beside(0, 14, Left)), (4, 0, 13));
    // The next fourteen, and around.
    assert_eq!((beside(10, 19, Down), beside(13, 19, Down), beside(14, 19, Up)), (14, 17, 10));
    assert_eq!((beside(14, 19, Down), beside(18, 19, Down), beside(0, 19, Up)), (18, 0, 18));
    assert_eq!((first_shown(13), first_shown(14), first_shown(30)), (0, 14, 28));
    for all in 1..45 {
        for at in 0..all {
            for way in [Up, Down, Left, Right] {
                assert!(beside(at, all, way) < all);
            }
            assert_eq!(beside(beside(at, all, Right), all, Left), at);
        }
        // Down alone comes back to the first one.
        let mut at = 0;
        assert!((0..all).any(|_| { at = beside(at, all, Down); at == 0 }), "{all}");
    }
    let l = MenuLayout::compute(&sample(), 1920, 1080).unwrap();
    for at in 0..14 {
        let (from, to) = (l.row_rects[at], l.row_rects[beside(at, 14, Down)]);
        assert!(to.y > from.y && (to.x - from.x).abs() < 1.0 || at >= 8, "{at}");
    }
}

#[test]
fn a_usual_value_is_said_shortly() {
    let words = [usual("default (m, k on RTX 20 and 30)"), usual("title (on)"), usual("quality")];
    assert_eq!(words, [Some("m, k on RTX 20 and 30"), Some("on"), None]);
    assert_eq!([short("m, k on RTX 20 and 30"), short("DLSS where the card has it, else FSR"), short("60 fps")], ["m", "DLSS", "60 fps"]);
    assert_eq!([capital("équilibré"), capital("2x"), capital("")], ["Équilibré", "2x", ""]);
}

#[test]
fn what_is_on_is_blue() {
    let on = |value: &str| is_on(&RowControl::Choice { value: value.into() });
    for value in ["on + boost", "2x", "Full", "title (on)", "default (4x)", "Enabled"] {
        assert!(on(value), "{value}");
    }
    for value in ["off", "default (off)", "0.25", "60 fps", "1x", "borderless", "quality"] {
        assert!(!on(value), "{value}");
    }
}

#[test]
fn every_theme_is_painted() {
    for name in ["nebula", "sunset", "ember", "obsidian", "paper", "zinc", "chalk", "ink"] {
        let theme = GlassTheme::from_palette(OverlayPalette::parse(name));
        let (c, l) = render_menu(&chosen(9, Some((5, 2))), 1280, 720, &theme).unwrap();
        let at = |x: f32, y: f32| c.pixels[y as usize * 1280 + x as usize];
        assert!((160..180).contains(&at(4.0, 4.0)[3]), "the game shows through");
        assert_eq!(at(l.card.x + 8.0, l.card.center_y())[3], 255);
        assert_ne!(at(l.card.x + 8.0, l.card.center_y())[..3], at(l.row_rects[0].x + 4.0, l.row_rects[0].center_y())[..3], "{name}");
    }
}

/// A picture of the menu over a made-up evening, to look at: `NEBULA_MENU_PREVIEW_OUT` says where it goes, `NEBULA_MENU_PREVIEW_ROW`
/// which setting is chosen.
#[test]
fn a_preview_when_it_is_asked_for() {
    let Some(out_path) = std::env::var_os("NEBULA_MENU_PREVIEW_OUT") else { return };
    let (w, h) = (1920u32, 1080u32);
    let mut scene = Canvas::new(w, h);
    // Paint a moody Vice-City twilight city-horizon backdrop so translucent
    // glassmorphism, rounded corners, and drop shadow are clearly visible.
    scene.fill_rounded_rect_grad_v(
        Rect::new(0.0, 0.0, w as f32, h as f32),
        0.0,
        [12, 18, 44, 255],
        [28, 16, 48, 255],
    );
    // Warm sunset glow near the horizon band.
    scene.fill_radial_glow(
        w as f32 * 0.22,
        h as f32 * 0.62,
        780.0,
        340.0,
        [255, 110, 172, 118],
        Rect::new(0.0, 0.0, w as f32, h as f32),
        0.0,
    );
    scene.fill_radial_glow(
        w as f32 * 0.78,
        h as f32 * 0.56,
        720.0,
        320.0,
        [255, 168, 76, 92],
        Rect::new(0.0, 0.0, w as f32, h as f32),
        0.0,
    );
    scene.fill_radial_glow(
        w as f32 * 0.52,
        h as f32 * 0.16,
        840.0,
        300.0,
        [56, 132, 246, 84],
        Rect::new(0.0, 0.0, w as f32, h as f32),
        0.0,
    );
    // Distant neon skyline silhouettes + reflections along the bottom third.
    let horizon_y = 690.0f32;
    scene.fill_rounded_rect_grad_v(
        Rect::new(0.0, horizon_y, w as f32, h as f32 - horizon_y),
        0.0,
        [11, 18, 38, 255],
        [5, 9, 20, 255],
    );
    let buildings = [
        (40.0, 180.0, 90.0),
        (145.0, 250.0, 110.0),
        (270.0, 160.0, 82.0),
        (1540.0, 240.0, 108.0),
        (1660.0, 310.0, 120.0),
        (1795.0, 210.0, 96.0),
    ];
    for (bx, bh, bw) in buildings {
        scene.fill_rounded_rect(
            Rect::new(bx, horizon_y - bh, bw, bh),
            2.0,
            [9, 15, 34, 245],
        );
        // Subtle neon rooftop trim.
        scene.fill_hline(bx + 4.0, horizon_y - bh + 2.0, bw - 8.0, 2.0, [255, 116, 190, 140]);
    }
    let mut model = sample();
    if let Some(at) = std::env::var("NEBULA_MENU_PREVIEW_ROW").ok().and_then(|v| v.parse::<usize>().ok()).filter(|&at| at < model.rows.len()) {
        model.rows.iter_mut().enumerate().for_each(|(i, r)| r.selected = i == at);
        model.cursor_one_based = at + 1;
    }
    let theme = GlassTheme::from_palette(OverlayPalette::NEBULA);
    let texts = ["native", "quality", "balanced", "performance", "ultra performance"].map(str::to_owned).to_vec();
    if model.selected_row().is_some_and(|r| matches!(r.control, RowControl::Choice { .. } | RowControl::SegmentedEdit { .. })) {
        model.choices = Some(Choices { texts, at: 1 });
    }
    render_menu(&model, w, h, &theme).unwrap().0.composite_onto(&mut scene, 0, 0);
    std::fs::write(out_path, encode_png_rgb(w, h, &scene.composite_over_rgb([0; 3]))).expect("a picture");
}

#[test]
fn a_mark_stays_with_its_word() {
    let lines = |v: &[&str]| v.iter().map(|&s| s.to_owned()).collect::<Vec<_>>();
    assert_eq!(keep_marks(lines(&["plus net. Natif", ": la taille", "de l'image"])), lines(&["plus net.", "Natif : la taille", "de l'image"]));
    assert_eq!(keep_marks(lines(&["seul", ": un"])), lines(&["seul", ": un"]));
}

/// How long the menu takes to paint: `cargo test --release -- --ignored --nocapture how_long`.
#[test]
#[ignore = "a measurement"]
fn how_long_it_takes() {
    let theme = GlassTheme::from_palette(OverlayPalette::NEBULA);
    for out in [(1920, 1080), (2560, 1440), (3840, 2160)] {
        let start = std::time::Instant::now();
        let _ = render_menu(&sample(), out.0, out.1, &theme);
        let first = start.elapsed();
        let start = std::time::Instant::now();
        (0..20).for_each(|_| drop(render_menu(&sample(), out.0, out.1, &theme)));
        println!("{out:?}: first {first:?}, then {:?}", start.elapsed() / 20);
    }
}
