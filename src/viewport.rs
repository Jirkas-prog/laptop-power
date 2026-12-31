use crate::view::{HEIGHT, WIDTH};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::GetClientRect};
pub const NAV: i32 = 72;
pub const TOP: i32 = 62;

#[derive(Clone, Copy)]
pub struct Viewport {
    pub scale: i32,
    pub w: i32,
    pub h: i32,
}
impl Viewport {
    pub unsafe fn read(hwnd: HWND, dpi: i32) -> Self {
        let mut r = std::mem::zeroed();
        GetClientRect(hwnd, &mut r);
        Self::new(r.right, r.bottom, dpi)
    }
    fn new(w: i32, h: i32, dpi: i32) -> Self {
        let fit = (w * 96 / (WIDTH + NAV)).min(h * 96 / (HEIGHT + TOP)).max(1);
        let scale = fit.min(dpi + ((fit - dpi).max(0) / 4).min(dpi / 4));
        Self {
            scale,
            w: (w * 96 + scale / 2) / scale,
            h: (h * 96 + scale / 2) / scale,
        }
    }
    pub fn x(self, x: i32) -> i32 {
        NAV + (x * (self.w - NAV) + WIDTH / 2) / WIDTH
    }
    pub fn y(self, y: i32) -> i32 {
        TOP + (y * (self.h - TOP) + HEIGHT / 2) / HEIGHT
    }
    pub fn area(self, [x, y, w, h]: [i32; 4]) -> [i32; 4] {
        let (a, b) = (self.x(x), self.y(y));
        [a, b, self.x(x + w) - a, self.y(y + h) - b]
    }
    pub fn control(self, rect: [i32; 4]) -> [i32; 4] {
        let [x, y, w, h] = self.area(rect);
        let height = h.min(rect[3] + 8);
        [x, y + (h - height) / 2, w, height]
    }
    pub fn point(self, lp: isize) -> Option<(i32, i32)> {
        let px = |v: i32| (v * 96 + self.scale / 2) / self.scale;
        let x = px(lp as i16 as i32) - NAV;
        let y = px((lp >> 16) as i16 as i32) - TOP;
        if x < 0 || y < 0 || self.w <= NAV || self.h <= TOP {
            return None;
        }
        Some((
            (x * WIDTH + (self.w - NAV) / 2) / (self.w - NAV),
            (y * HEIGHT + (self.h - TOP) / 2) / (self.h - TOP),
        ))
    }
}
#[test]
fn hit_testing_matches_reflow() {
    for (w, h, dpi) in [
        (990, 640, 96),
        (1920, 1080, 144),
        (2520, 1400, 192),
        (940, 1500, 120),
    ] {
        let v = Viewport::new(w, h, dpi);
        let px = |x: i32| ((x * v.scale + 48) / 96) as isize;
        let p = v.point(px(v.x(330)) | (px(v.y(232)) << 16)).unwrap();
        assert!((p.0 - 330).abs() <= 1 && (p.1 - 232).abs() <= 1);
        let [a, b, c, d] = v.area([0, 0, WIDTH, HEIGHT]);
        assert!((px(a + c) as i32 - w).abs() < 2 && (px(b + d) as i32 - h).abs() < 2);
    }
}
