//! The area in which the title draws nearby things at full detail keeps still while the camera
//! does: its far corners are worked out in double precision.
//!
//! Each frame the title builds its cull view (`title+a1c600`) from a view slot: its camera at
//! `+0x40`, its projection at `+0x80` and its viewport at `+0x200`, row-vector 4x4 matrices of
//! f32. It asks a function (`title+55ca220`) for the points of the viewport's four corners at
//! depth 0 and depth 1, and builds the area from them. That function multiplies the three
//! matrices and inverts the product in f32, with reciprocal estimates. The far plane is 10,000
//! units out and the near one at 0.05, so at depth 1 the point's `w` is about 1e-4 before the
//! divide: its rounding moves each far corner by a hundred units or more from one frame to the
//! next with the camera still. The title's test of which nearby objects take their most detailed
//! level reads that area, so at its edge flowers beside the player drop out for single frames.
//! The faster the frames, the more often that is seen.
//!
//! So the build's eight calls of that function come to [`corner`]: the title's function, then
//! the far point worked out again from the same matrices in f64. The near point, the corners
//! asked for and the rest of the build stay the title's.
//!
//! `LARP_CULL_AREA=0` keeps the title's far points.
//!
//! Ported from PengVIn 0.3.2 by joshdude (`cull_area.rs`, GPL-3.0-or-later).

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use crate::sites::{Switch, alternates};

use crate::sites::{self, Site};

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

const NAME: &str = "LARP_CULL_AREA";
static SWITCH: Switch = Switch::new(NAME, true);

/// The function's prologue and its loads of the camera and projection from the slot (`rcx`).
const CORNER: Site = (
    0x55c_a220,
    &[
        0x48, 0x81, 0xec, 0x88, 0x00, 0x00, 0x00, 0xc5, 0x78, 0x29, 0x6c, 0x24, 0x70, 0xc5, 0x78, 0x29, 0x64, 0x24,
        0x60, 0xc5, 0x78, 0x29, 0x5c, 0x24, 0x50, 0xc5, 0x78, 0x29, 0x54, 0x24, 0x40, 0xc5, 0x78, 0x29, 0x4c, 0x24,
        0x30, 0xc5, 0x78, 0x29, 0x44, 0x24, 0x20, 0xc5, 0xf8, 0x29, 0x7c, 0x24, 0x10, 0xc5, 0xf8, 0x29, 0x34, 0x24,
        0xc5, 0xf8, 0x28, 0xa9, 0x90, 0x00, 0x00, 0x00, 0xc4, 0xe2, 0x79, 0x18, 0x41, 0x44, 0xc5, 0x78, 0x28, 0x81,
        0xb0, 0x00, 0x00, 0x00, 0xc4, 0x62, 0x79, 0x18, 0x49, 0x4c, 0xc5, 0xf8, 0x28, 0xb1, 0x80, 0x00, 0x00, 0x00,
        0xc4, 0xe2, 0x79, 0x18, 0x59, 0x40, 0xc5, 0xf8, 0x28, 0xb9, 0xa0, 0x00, 0x00, 0x00,
    ],
);

/// The build's calls of it: four for the area of five points, four for the one of eight.
const CALLS: [(usize, [u8; 5]); 8] = [
    (0xa1_c6c9, [0xe8, 0x52, 0xdb, 0xba, 0x04]),
    (0xa1_c6e6, [0xe8, 0x35, 0xdb, 0xba, 0x04]),
    (0xa1_c703, [0xe8, 0x18, 0xdb, 0xba, 0x04]),
    (0xa1_c720, [0xe8, 0xfb, 0xda, 0xba, 0x04]),
    (0xa1_c8ab, [0xe8, 0x70, 0xd9, 0xba, 0x04]),
    (0xa1_c8cd, [0xe8, 0x4e, 0xd9, 0xba, 0x04]),
    (0xa1_c8ef, [0xe8, 0x2c, 0xd9, 0xba, 0x04]),
    (0xa1_c914, [0xe8, 0x07, 0xd9, 0xba, 0x04]),
];

/// Where the slot keeps its camera, projection and viewport.
const CAMERA: usize = 0x40;
const PROJECTION: usize = 0x80;
const VIEWPORT: usize = 0x200;

/// (the slot, the corner's x and y in the viewport, the point at depth 0, the point at depth 1).
type Corner = unsafe extern "system" fn(*const u8, f32, f32, *mut [f32; 4], *mut [f32; 4]);

/// The title's function, from before the calls are changed.
static TITLE: AtomicUsize = AtomicUsize::new(0);

/// Before the title runs. An error: a call could be neither changed nor given back.
///
/// # Safety
/// The image for `hash`, of `size` bytes, is mapped at `base` for as long as the process lives,
/// and no title thread runs yet.
pub unsafe fn install(hash: &str, base: usize, size: usize) -> Result<(), String> {
    if !SWITCH.on() && !alternates(NAME) {
        return Ok(());
    }
    if hash != BUILD {
        tracing::warn!("hook: the cull area's far corners stay the title's: not the build it knows");
        return Ok(());
    }
    let calls = CALLS.iter().map(|(at, bytes)| -> Site { (*at, bytes) });
    // SAFETY: the caller's.
    if let Some(at) = unsafe { sites::unlike(base, size, calls.chain([CORNER])) } {
        tracing::warn!("hook: the cull area's far corners stay the title's: other bytes at title+{at:x}");
        return Ok(());
    }
    TITLE.store(base + CORNER.0, Relaxed);
    for (at, bytes) in CALLS {
        // SAFETY: a direct call of the title's function, compared above; the hook has its signature.
        match unsafe { larp_loader::call_site(base + at, &bytes, corner as *const () as usize) } {
            Ok(()) => {}
            // Those before it stay: each corner is good by itself.
            Err(error) => {
                tracing::warn!(%error, "hook: the cull area's far corners from title+{at:x} on stay the title's");
                return Ok(());
            }
        }
    }
    tracing::info!("hook: the cull area's far corners are worked out in double precision (8 calls)");
    Ok(())
}

/// The build's call of the corner function.
unsafe extern "system" fn corner(slot: *const u8, x: f32, y: f32, near: *mut [f32; 4], far: *mut [f32; 4]) {
    // SAFETY: the title's function, stored before a call could come here, with its caller's arguments.
    unsafe { std::mem::transmute::<usize, Corner>(TITLE.load(Relaxed))(slot, x, y, near, far) };
    if !SWITCH.on() {
        return;
    }
    // SAFETY: the slot the function just read its matrices from.
    let matrix = |at: usize| unsafe { slot.add(at).cast::<[f32; 16]>().read_unaligned() };
    if let Some(point) = far_point(&matrix(CAMERA), &matrix(PROJECTION), &matrix(VIEWPORT), x, y) {
        // SAFETY: the point the function just wrote.
        unsafe { far.write_unaligned(point) };
    }
}

type Matrix = [[f64; 4]; 4];

fn widened(m: &[f32; 16]) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| f64::from(m[r * 4 + c])))
}

fn product(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| a[r][k] * b[k][c]).sum()))
}

/// Gauss-Jordan with partial pivoting; `None` for a matrix with no inverse.
fn inverse(m: &Matrix) -> Option<Matrix> {
    let mut a = *m;
    let mut inv: Matrix = std::array::from_fn(|r| std::array::from_fn(|c| if r == c { 1.0 } else { 0.0 }));
    for col in 0..4 {
        let pivot = (col..4).max_by(|&x, &y| a[x][col].abs().total_cmp(&a[y][col].abs()))?;
        a.swap(pivot, col);
        inv.swap(pivot, col);
        let d = a[col][col];
        if d == 0.0 || !d.is_finite() {
            return None;
        }
        for c in 0..4 {
            a[col][c] /= d;
            inv[col][c] /= d;
        }
        for r in (0..4).filter(|&r| r != col) {
            let k = a[r][col];
            for c in 0..4 {
                a[r][c] -= k * a[col][c];
                inv[r][c] -= k * inv[col][c];
            }
        }
    }
    Some(inv)
}

/// The world point that the camera, projection and viewport put at `(x, y)` in the viewport at
/// depth 1, as the title's function gives it (`w` 1).
fn far_point(camera: &[f32; 16], projection: &[f32; 16], viewport: &[f32; 16], x: f32, y: f32) -> Option<[f32; 4]> {
    let to_viewport = product(&product(&widened(camera), &widened(projection)), &widened(viewport));
    let from_viewport = inverse(&to_viewport)?;
    let at = [f64::from(x), f64::from(y), 1.0, 1.0];
    let h: [f64; 4] = std::array::from_fn(|c| (0..4).map(|k| at[k] * from_viewport[k][c]).sum());
    let point = [(h[0] / h[3]) as f32, (h[1] / h[3]) as f32, (h[2] / h[3]) as f32, 1.0];
    point.iter().all(|v| v.is_finite()).then_some(point)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera at `c` turned a quarter turn about z (world x is its y, world y its -x), with the
    /// title's projection, moved by `jitter`, and its 416x240 cull viewport.
    fn title_like(c: [f32; 3], jitter: [f32; 2]) -> ([f32; 16], [f32; 16], [f32; 16]) {
        let camera = [
            0.0, 1.0, 0.0, 0.0, //
            -1.0, 0.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            c[1], -c[0], -c[2], 1.0,
        ];
        let projection = [
            1.218_750_1, 0.0, 0.0, 0.0, //
            0.0, 2.166_667, 0.0, 0.0, //
            jitter[0], jitter[1], -1.000_005, -1.0, //
            0.0, 0.0, -0.050_000_25, 0.0,
        ];
        let viewport = [
            208.0, 0.0, 0.0, 0.0, //
            0.0, -120.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            208.0, 120.0, 0.0, 1.0,
        ];
        (camera, projection, viewport)
    }

    /// The viewport's corners, and where they are from -1 to 1.
    const CORNERS: [([f32; 2], [f64; 2]); 4] = [
        ([0.0, 0.0], [-1.0, 1.0]),
        ([416.0, 0.0], [1.0, 1.0]),
        ([416.0, 240.0], [1.0, -1.0]),
        ([0.0, 240.0], [-1.0, -1.0]),
    ];

    /// What [`far_point`] should give, from the view's own geometry.
    fn exact(c: [f32; 3], jitter: [f32; 2], ndc: [f64; 2]) -> [f64; 3] {
        let (_, projection, _) = title_like(c, jitter);
        let p = |i: usize| f64::from(projection[i]);
        // Depth 1: (z p10 + p14) / (z p11) = 1, so the far plane is at z = p14 / (p11 - p10).
        let z = p(14) / (p(11) - p(10));
        let seen = |axis: usize| (ndc[axis] * z * p(11) - z * f64::from(jitter[axis])) / p(axis * 5);
        [f64::from(c[0]) + seen(1), f64::from(c[1]) - seen(0), f64::from(c[2]) + z]
    }

    fn off(got: [f32; 4], want: [f64; 3]) -> f64 {
        (0..3).map(|k| (f64::from(got[k]) - want[k]).powi(2)).sum::<f64>().sqrt()
    }

    const PLACE: [f32; 3] = [-3805.496, -6096.4756, 2592.5566];

    #[test]
    fn far_corners_lie_on_the_far_plane_through_the_viewport_corners() {
        for jitter in [[0.0, 0.0], [0.0007, -0.0011]] {
            let (camera, projection, viewport) = title_like(PLACE, jitter);
            for ([x, y], ndc) in CORNERS {
                let got = far_point(&camera, &projection, &viewport, x, y).expect("an invertible view");
                assert!(off(got, exact(PLACE, jitter, ndc)) < 0.02, "{x} {y}: {got:?}");
                assert_eq!(got[3], 1.0);
            }
        }
    }

    #[test]
    fn a_view_with_no_inverse_leaves_the_titles_point() {
        let (camera, projection, _) = title_like(PLACE, [0.0; 2]);
        assert_eq!(far_point(&camera, &projection, &[0.0; 16], 0.0, 0.0), None);
        assert_eq!(far_point(&camera, &[f32::NAN; 16], &camera, 0.0, 0.0), None);
    }

    /// `LARP_TITLE_EXE=<exe> cargo test -p larp cull_area -- --ignored --nocapture`
    #[test]
    #[ignore = "needs the player's copy of the title (LARP_TITLE_EXE)"]
    fn the_titles_far_corners_swing_and_ours_do_not() {
        let image = sites::tests::title();
        let (base, size) = (image.base(), image.info().size_of_image as usize);
        #[repr(C, align(32))]
        struct Slot([u8; 0x240]);
        let mut slot = Slot([0; 0x240]);
        // SAFETY: the title's function, which only reads the slot and writes the two points.
        let title: Corner = unsafe { std::mem::transmute(base + CORNER.0) };
        let mut ask = |ask: Corner, jitter: [f32; 2], [x, y]: [f32; 2]| {
            #[repr(align(16))]
            struct Point([f32; 4]);
            let (camera, projection, viewport) = title_like(PLACE, jitter);
            for (at, matrix) in [(CAMERA, camera), (PROJECTION, projection), (VIEWPORT, viewport)] {
                for (i, v) in matrix.iter().enumerate() {
                    slot.0[at + 4 * i..][..4].copy_from_slice(&v.to_le_bytes());
                }
            }
            let (mut near, mut far) = (Point([0.0; 4]), Point([0.0; 4]));
            // SAFETY: a whole slot and two points of its own.
            unsafe { ask(slot.0.as_ptr(), x, y, &mut near.0, &mut far.0) };
            (near.0, far.0)
        };
        // SAFETY: the retail image, with nothing of it running.
        unsafe { install(BUILD, base, size) }.unwrap();
        for (at, bytes) in CALLS {
            // SAFETY: a call of the mapped image.
            assert_ne!(unsafe { ((base + at) as *const [u8; 5]).read() }, bytes, "title+{at:x}");
        }
        let (mut theirs, mut ours) = (Vec::new(), Vec::new());
        for step in 0..64 {
            // The camera stands still; only its jitter moves, within a pixel of a 416x240 view.
            let jitter = [(step as f32 * 0.61).sin() / 416.0, (step as f32 * 0.37).cos() / 240.0];
            for (at, ndc) in CORNERS {
                let ((near, far), (same, better)) = (ask(title, jitter, at), ask(corner, jitter, at));
                assert_eq!(near.map(f32::to_bits), same.map(f32::to_bits), "the near point is the title's");
                theirs.push(off(far, exact(PLACE, jitter, ndc)));
                ours.push(off(better, exact(PLACE, jitter, ndc)));
            }
        }
        for (whose, offs) in [("the title's", &mut theirs), ("ours", &mut ours)] {
            offs.sort_by(f64::total_cmp);
            println!("{whose}: off by {:.3} units (median), {:.3} at most", offs[offs.len() / 2], offs[offs.len() - 1]);
        }
        assert!(ours.iter().all(|&off| off < 0.05) && theirs[theirs.len() / 2] > 1.0);
    }
}
