//! Where a window is.

/// From the top left corner of the main screen: real pixels on Windows, points on a Mac.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    /// `self` with the edges in `edge` ("n", "se", ...) moved by `by` from where they were in `from`. The other edges
    /// stay, it never gets smaller than `least`, and the moved edges do not leave `free`.
    pub fn dragged(self, from: Rect, edge: &str, by: (i32, i32), least: (i32, i32), free: Rect) -> Rect {
        let (mut l, mut t, mut r, mut b) = (self.x, self.y, self.x + self.w, self.y + self.h);
        if edge.contains('w') {
            l = (from.x + by.0).max(free.x).min(r - least.0);
        }
        if edge.contains('e') {
            r = (from.x + from.w + by.0).min(free.x + free.w).max(l + least.0);
        }
        if edge.contains('n') {
            t = (from.y + by.1).max(free.y).min(b - least.1);
        }
        if edge.contains('s') {
            b = (from.y + from.h + by.1).min(free.y + free.h).max(t + least.1);
        }
        Rect { x: l, y: t, w: r - l, h: b - t }
    }
}
