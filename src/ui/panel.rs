//! Centered info panel (shortcuts list, about): geometry and scrolling (pure).

use super::text::display_width;
use super::topbar::BarMetrics;
use crate::layout::Rect;
use crate::ui::{centered, modal_extent};

pub struct InfoPanel {
    pub title: String,
    pub lines: Vec<String>,
    /// First body line shown; the title never scrolls.
    pub scroll: usize,
    /// The body line that is a URL: drawn as a link, a click opens it.
    pub link: Option<usize>,
}

/// One body row as drawn: a line, or a marker standing in for the rows
/// scrolled out above or below (it replaces the first / last visible line).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelRow<'a> {
    Line(&'a str),
    MoreAbove(usize),
    MoreBelow(usize),
}

/// A marker row's text ("↑ 3 more" / "↓ 3 more"); None for a line.
pub fn more_text(row: PanelRow<'_>) -> Option<String> {
    match row {
        PanelRow::Line(_) => None,
        PanelRow::MoreAbove(n) => Some(format!("↑ {n} more")),
        PanelRow::MoreBelow(n) => Some(format!("↓ {n} more")),
    }
}

/// Fewest visible rows that get "more" markers; smaller panels show lines only.
const MIN_ROWS_FOR_MARKERS: usize = 3;

impl InfoPanel {
    pub fn new(title: impl Into<String>, lines: Vec<String>) -> Self {
        Self {
            title: title.into(),
            lines,
            scroll: 0,
            link: None,
        }
    }

    /// Body line `i` is a URL: drawn as a link, a click opens it.
    pub fn with_link(mut self, i: usize) -> Self {
        self.link = (i < self.lines.len()).then_some(i);
        self
    }

    /// The link's URL when (`x`, `y`) is over its text in a `win_w` × `win_h` window
    /// (scrolled out or hidden under a marker, it is not there).
    pub fn link_at(&self, win_w: i32, win_h: i32, bm: &BarMetrics, x: i32, y: i32) -> Option<&str> {
        let i = self.link?;
        let r = self.rect(win_w, win_h, bm);
        let visible = self.visible_lines(r, bm);
        // The rows borrow the lines: find this very string, not an equal one.
        let row = self.body_rows(visible).into_iter().position(
            |row| matches!(row, PanelRow::Line(l) if std::ptr::eq(l, self.lines[i].as_str())),
        )?;
        let top = r.y + 2 * bm.pad + bm.cell_h + row as i32 * bm.cell_h;
        let text_w = (display_width(&self.lines[i]) as i32 * bm.cell_w).min(r.w - 2 * bm.pad);
        let text = Rect {
            x: r.x + bm.pad,
            y: top,
            w: text_w,
            h: bm.cell_h,
        };
        text.contains(x, y).then_some(self.lines[i].as_str())
    }

    /// Whole body rows that fit in `rect` (as returned by `rect`) below the title.
    pub fn visible_lines(&self, rect: Rect, bm: &BarMetrics) -> usize {
        let rows = (rect.h - 3 * bm.pad - bm.cell_h).max(0) / bm.cell_h.max(1);
        (rows as usize).min(self.lines.len())
    }

    fn max_scroll(&self, visible: usize) -> usize {
        self.lines.len().saturating_sub(visible)
    }

    /// Scroll by `delta` lines with `visible` rows shown, clamped so the last
    /// line can reach the bottom row. True when the position changed.
    pub fn scroll_by(&mut self, delta: isize, visible: usize) -> bool {
        let max = self.max_scroll(visible);
        let from = self.scroll.min(max) as isize;
        let to = from.saturating_add(delta).clamp(0, max as isize) as usize;
        let changed = to != self.scroll;
        self.scroll = to;
        changed
    }

    /// The `visible` body rows at the current scroll position. With at least
    /// three rows, hidden lines above / below are counted by a marker in the
    /// first / last row (the line it covers counts as hidden).
    pub fn body_rows(&self, visible: usize) -> Vec<PanelRow<'_>> {
        let len = self.lines.len();
        let visible = visible.min(len);
        // A scroll past the end (the panel grew) shows the end.
        let start = self.scroll.min(self.max_scroll(visible));
        let mut rows: Vec<PanelRow<'_>> = self.lines[start..start + visible]
            .iter()
            .map(|l| PanelRow::Line(l))
            .collect();
        if visible >= MIN_ROWS_FOR_MARKERS {
            if start > 0 {
                rows[0] = PanelRow::MoreAbove(start + 1);
            }
            let below = len - start - visible;
            if below > 0 {
                rows[visible - 1] = PanelRow::MoreBelow(below + 1);
            }
        }
        rows
    }

    /// Centered; at most 90% of the window in each direction (lines past that
    /// scroll). A panel that scrolls is wide enough for its "more" markers.
    pub fn rect(&self, win_w: i32, win_h: i32, bm: &BarMetrics) -> Rect {
        // Title row, a pad gap, then the body lines.
        let want_h = (self.lines.len() as i32 + 1) * bm.cell_h + 3 * bm.pad;
        let h = modal_extent(want_h, win_h);
        let scrolls = h < want_h;
        let marker = more_text(PanelRow::MoreBelow(self.lines.len())).filter(|_| scrolls);
        let cols = self
            .lines
            .iter()
            .chain([&self.title])
            .chain(marker.as_ref())
            .map(|l| display_width(l))
            .max()
            .unwrap_or(0) as i32;
        let want_w = cols * bm.cell_w + 2 * bm.pad;
        centered(modal_extent(want_w, win_w), h, win_w, win_h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(n: usize) -> InfoPanel {
        InfoPanel::new(
            "Shortcuts",
            (0..n).map(|i| format!("line {i} of text")).collect(),
        )
    }

    #[test]
    fn panel_centered_and_clamped() {
        let p = panel(3);
        let r = p.rect(800, 600, &BarMetrics::test());
        assert_eq!(r.w, 14 * 8 + 12);
        assert_eq!(r.x, (800 - r.w) / 2);
        assert_eq!(r.y, (600 - r.h) / 2);
        // Many lines clamp to 90% of the window height.
        let r = panel(200).rect(800, 600, &BarMetrics::test());
        assert_eq!(r.h, 540);
        assert_eq!(r.y, 30);
        // A long line clamps to 90% of the width.
        let wide = InfoPanel::new("t", vec!["x".repeat(500)]);
        assert_eq!(wide.rect(800, 600, &BarMetrics::test()).w, 720);
    }

    #[test]
    fn scrolling_panel_fits_its_marker() {
        let bm = BarMetrics::test();
        let short = |n: usize| InfoPanel::new("T", (0..n).map(|i| i.to_string()).collect());
        // "↓ 100 more" is 10 columns, wider than any line.
        assert_eq!(short(100).rect(800, 600, &bm).w, 10 * 8 + 12);
        // No marker when everything fits.
        assert_eq!(short(5).rect(800, 600, &bm).w, 8 + 12);
    }

    #[test]
    fn panel_never_negative() {
        for (w, h) in [(0, 0), (1, 1), (5, 3)] {
            let r = panel(5).rect(w, h, &BarMetrics::test());
            assert!(r.x >= 0 && r.y >= 0 && r.w >= 0 && r.h >= 0, "{r:?}");
        }
    }

    #[test]
    fn visible_lines_fit_below_title() {
        let bm = BarMetrics::test();
        let p = panel(200);
        let r = p.rect(800, 600, &bm);
        // 540 px: pad, title, pad, rows, pad.
        assert_eq!(p.visible_lines(r, &bm), ((540 - 3 * 6 - 16) / 16) as usize);
        let p = panel(3);
        assert_eq!(p.visible_lines(p.rect(800, 600, &bm), &bm), 3);
        assert_eq!(p.visible_lines(p.rect(5, 5, &bm), &bm), 0);
    }

    #[test]
    fn scroll_clamps_to_content() {
        let mut p = panel(10);
        assert!(!p.scroll_by(-1, 4));
        assert!(p.scroll_by(3, 4));
        assert_eq!(p.scroll, 3);
        assert!(p.scroll_by(100, 4));
        assert_eq!(p.scroll, 6);
        assert!(!p.scroll_by(1, 4));
        assert!(p.scroll_by(-100, 4));
        assert_eq!(p.scroll, 0);
        // Everything fits: nothing to scroll.
        assert!(!p.scroll_by(5, 10));
        assert!(!p.scroll_by(5, 20));
        assert_eq!(p.scroll, 0);
    }

    #[test]
    fn body_rows_mark_hidden_lines() {
        use PanelRow::*;
        let mut p = panel(10);
        let l = |i: usize| format!("line {i} of text");
        assert_eq!(
            p.body_rows(4),
            [Line(&l(0)), Line(&l(1)), Line(&l(2)), MoreBelow(7)]
        );
        p.scroll_by(2, 4);
        assert_eq!(
            p.body_rows(4),
            [MoreAbove(3), Line(&l(3)), Line(&l(4)), MoreBelow(5)]
        );
        p.scroll_by(100, 4);
        assert_eq!(
            p.body_rows(4),
            [MoreAbove(7), Line(&l(7)), Line(&l(8)), Line(&l(9))]
        );
        // Too few rows for markers; everything fitting needs none.
        assert_eq!(p.body_rows(2), [Line(&l(6)), Line(&l(7))]);
        // Scrolled past the end (the window grew): shown as the end.
        p.scroll = 100;
        assert_eq!(p.body_rows(4)[3], Line(&l(9)));
        let p = panel(2);
        assert_eq!(p.body_rows(5), [Line(&l(0)), Line(&l(1))]);
    }

    #[test]
    fn link_hit_on_its_text_only() {
        let bm = BarMetrics::test();
        let p = InfoPanel::new(
            "About",
            vec!["a much longer line".into(), "https://x".into()],
        )
        .with_link(1);
        let r = p.rect(800, 600, &bm);
        // Title row, then line 0, then the link: pad, title, pad, row 0.
        let y = r.y + 2 * bm.pad + bm.cell_h + bm.cell_h + 1;
        let x = r.x + bm.pad;
        assert_eq!(p.link_at(800, 600, &bm, x, y), Some("https://x"));
        // Past its 9 columns, on line 0, outside the panel: no link.
        assert_eq!(p.link_at(800, 600, &bm, x + 9 * bm.cell_w, y), None);
        assert_eq!(p.link_at(800, 600, &bm, x, y - bm.cell_h), None);
        assert_eq!(p.link_at(800, 600, &bm, x - bm.pad - 1, y), None);
        // No link line, or one past the end: never a hit.
        let plain = InfoPanel::new("About", vec!["https://x".into()]);
        assert_eq!(plain.link_at(800, 600, &bm, x, y - bm.cell_h), None);
        assert_eq!(plain.with_link(5).link, None);
    }

    #[test]
    fn link_scrolled_out_is_not_hit() {
        let bm = BarMetrics::test();
        let mut lines: Vec<String> = (0..100).map(|i| i.to_string()).collect();
        lines[0] = "https://x".into();
        let mut p = InfoPanel::new("T", lines).with_link(0);
        let r = p.rect(800, 600, &bm);
        let (x, y) = (r.x + bm.pad, r.y + 2 * bm.pad + bm.cell_h + 1);
        assert_eq!(p.link_at(800, 600, &bm, x, y), Some("https://x"));
        p.scroll = 10;
        assert_eq!(p.link_at(800, 600, &bm, x, y), None);
    }
}
