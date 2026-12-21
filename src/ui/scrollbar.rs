//! The thin scrollbar shown over a pane while it is scrolled back (pure geometry). The pointer
//! grabs it anywhere in a strip along the pane's right edge, wider than the thumb.

use crate::layout::Rect;

/// Thumb width, right inset and minimum height at scale 1.
const WIDTH_PX: f64 = 4.0;
const INSET_PX: f64 = 2.0;
const MIN_HEIGHT_PX: f64 = 16.0;
/// Thumb width while hovered or dragged, and the width of the strip that grabs it.
const WIDE_PX: f64 = 8.0;
const GRAB_PX: f64 = 14.0;

/// The thumb of a pane showing `lines` rows over `history` rows of scrollback, scrolled
/// back by `display_offset`. None without history. Offset 0 puts the thumb at the bottom
/// of the pane, offset == history at the top.
pub fn scrollbar_thumb(
    pane: Rect,
    lines: usize,
    history: usize,
    display_offset: usize,
    scale: f64,
) -> Option<Rect> {
    if history == 0 || lines == 0 {
        return None;
    }
    let px = |v: f64| (v * scale).round() as i32;
    let w = px(WIDTH_PX);
    let total = (lines + history) as f64;
    let h = ((f64::from(pane.h) * lines as f64 / total).round() as i32)
        .max(px(MIN_HEIGHT_PX))
        .min(pane.h);
    let offset = display_offset.min(history);
    let travel = f64::from(pane.h - h);
    let from_top = (travel * (history - offset) as f64 / history as f64).round() as i32;
    Some(Rect {
        x: pane.x + pane.w - px(INSET_PX) - w,
        y: pane.y + from_top,
        w,
        h,
    })
}

/// `thumb` as drawn while hovered or dragged: wider, same right edge.
pub fn widened(thumb: Rect, scale: f64) -> Rect {
    let w = (WIDE_PX * scale).round() as i32;
    Rect {
        x: thumb.x + thumb.w - w,
        w,
        ..thumb
    }
}

/// The strip along `pane`'s right edge where a press grabs the scrollbar.
pub fn grab_zone(pane: Rect, scale: f64) -> Rect {
    let w = ((GRAB_PX * scale).round() as i32).min(pane.w);
    Rect {
        x: pane.x + pane.w - w,
        w,
        ..pane
    }
}

/// The display offset that puts the thumb's top at `top` (window pixels): the inverse of
/// `scrollbar_thumb`, clamped to the history. None without history.
pub fn offset_for_top(
    pane: Rect,
    lines: usize,
    history: usize,
    top: i32,
    scale: f64,
) -> Option<usize> {
    let thumb = scrollbar_thumb(pane, lines, history, 0, scale)?;
    let travel = pane.h - thumb.h;
    if travel <= 0 {
        return Some(0);
    }
    let from_top = (top - pane.y).clamp(0, travel);
    let back = (history as f64 * f64::from(travel - from_top) / f64::from(travel)).round();
    Some((back as usize).min(history))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANE: Rect = Rect {
        x: 100,
        y: 50,
        w: 400,
        h: 300,
    };

    #[test]
    fn thumb_none_without_history() {
        assert_eq!(scrollbar_thumb(PANE, 25, 0, 0, 1.0), None);
    }

    #[test]
    fn thumb_at_bottom_when_not_scrolled() {
        let t = scrollbar_thumb(PANE, 25, 75, 0, 1.0).unwrap();
        // 300 × 25 / 100 = 75 px tall, flush with the bottom.
        assert_eq!((t.w, t.h), (4, 75));
        assert_eq!(t.y + t.h, PANE.y + PANE.h);
        // 2 px inset from the right edge.
        assert_eq!(t.x + t.w, PANE.x + PANE.w - 2);
    }

    #[test]
    fn thumb_at_top_when_fully_scrolled() {
        let t = scrollbar_thumb(PANE, 25, 75, 75, 1.0).unwrap();
        assert_eq!(t.y, PANE.y);
    }

    #[test]
    fn thumb_mid_range() {
        // 75 px thumb, 225 px of travel; a third of the history back is a third from the
        // bottom, so two thirds down from the top: 150 px.
        let t = scrollbar_thumb(PANE, 25, 75, 25, 1.0).unwrap();
        assert_eq!((t.y, t.h), (PANE.y + 150, 75));
    }

    #[test]
    fn thumb_min_height() {
        let t = scrollbar_thumb(PANE, 25, 1_000_000, 0, 1.0).unwrap();
        assert_eq!(t.h, 16);
        let t = scrollbar_thumb(PANE, 25, 1_000_000, 0, 1.5).unwrap();
        assert_eq!((t.w, t.h), (6, 24));
    }

    #[test]
    fn widened_keeps_right_edge() {
        let t = scrollbar_thumb(PANE, 25, 75, 0, 1.0).unwrap();
        let w = widened(t, 1.0);
        assert_eq!((w.w, w.y, w.h), (8, t.y, t.h));
        assert_eq!(w.x + w.w, t.x + t.w);
        assert_eq!(widened(t, 2.0).w, 16);
    }

    #[test]
    fn grab_zone_is_the_right_strip() {
        let z = grab_zone(PANE, 1.0);
        assert_eq!(
            (z.x, z.y, z.w, z.h),
            (PANE.x + PANE.w - 14, PANE.y, 14, PANE.h)
        );
        let t = scrollbar_thumb(PANE, 25, 75, 0, 1.0).unwrap();
        assert!(z.contains(t.x, t.y) && z.contains(t.x + t.w - 1, t.y));
        // Never wider than a narrow pane.
        let narrow = Rect { w: 5, ..PANE };
        assert_eq!(grab_zone(narrow, 1.0).w, 5);
    }

    #[test]
    fn offset_for_top_inverts_the_thumb() {
        for offset in [0, 1, 25, 50, 74, 75] {
            let t = scrollbar_thumb(PANE, 25, 75, offset, 1.0).unwrap();
            assert_eq!(offset_for_top(PANE, 25, 75, t.y, 1.0), Some(offset));
        }
        // Long history: within one line's worth of pixels.
        let t = scrollbar_thumb(PANE, 25, 10_000, 4_000, 1.0).unwrap();
        let back = offset_for_top(PANE, 25, 10_000, t.y, 1.0).unwrap();
        assert!(back.abs_diff(4_000) <= 10_000 / 284 + 1, "{back}");
    }

    #[test]
    fn offset_for_top_clamps() {
        assert_eq!(offset_for_top(PANE, 25, 75, PANE.y - 500, 1.0), Some(75));
        assert_eq!(offset_for_top(PANE, 25, 75, PANE.y + 5_000, 1.0), Some(0));
        assert_eq!(offset_for_top(PANE, 25, 0, PANE.y, 1.0), None);
        // A thumb as tall as the pane has nowhere to go.
        let short = Rect { h: 10, ..PANE };
        assert_eq!(offset_for_top(short, 25, 75, short.y, 1.0), Some(0));
    }
}
