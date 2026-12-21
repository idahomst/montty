//! Dragging a pane's scrollbar. While it shows, a left press in the strip along the pane's
//! right edge grabs the thumb (a press beside the thumb first centers it on the pointer) and
//! motion scrolls the view until the release. A hovered or dragged thumb is drawn wider.

use std::time::Instant;

use alacritty_terminal::grid::{Dimensions, Scroll};

use super::mouse::divider_at;
use super::{Window, scrollbar_visible};
use crate::layout::{PaneId, Rect};
use crate::ui::scrollbar::{grab_zone, offset_for_top, scrollbar_thumb};

/// The scrollbar being dragged.
#[derive(Clone, Copy)]
pub(super) struct ThumbDrag {
    pane: PaneId,
    /// Pointer y minus the thumb's top, kept through the drag so the thumb doesn't jump.
    grab: i32,
}

/// Where the pointer grabs a `thumb` pressed at `y`: where it is on the thumb, or the
/// middle for a press beside it (the thumb then jumps there).
fn grab_offset(thumb: Rect, y: i32) -> i32 {
    if (thumb.y..thumb.y + thumb.h).contains(&y) {
        y - thumb.y
    } else {
        thumb.h / 2
    }
}

impl Window {
    /// The pane whose shown scrollbar's grab strip is under the pointer, with the pane's rect
    /// and the thumb. A divider's hit zone wins over the strip.
    fn scrollbar_under_pointer(&self) -> Option<(PaneId, Rect, Rect)> {
        let (x, y) = self.mouse.pos();
        let (id, rect) = self.pane_at(x, y)?;
        if !grab_zone(rect, self.scale).contains(x, y)
            || divider_at(&self.tabs.active().tree.dividers(self.area()), x, y).is_some()
        {
            return None;
        }
        let term = self.panes.get(&id)?.term.lock();
        let grid = term.grid();
        let offset = grid.display_offset();
        if !scrollbar_visible(offset, self.scrolled.get(&id).copied(), Instant::now()) {
            return None;
        }
        let lines = grid.screen_lines();
        let thumb = scrollbar_thumb(rect, lines, grid.history_size(), offset, self.scale)?;
        Some((id, rect, thumb))
    }

    /// A left press on a shown scrollbar grabs it and focuses its pane. True when it did.
    pub(super) fn scrollbar_press(&mut self) -> bool {
        let Some((pane, rect, thumb)) = self.scrollbar_under_pointer() else {
            return false;
        };
        let y = self.mouse.pos().1;
        let grab = grab_offset(thumb, y);
        self.mouse.clicks.clear();
        if pane != self.tabs.active().focused {
            self.set_focus(pane);
        }
        self.mouse.thumb = Some(ThumbDrag { pane, grab });
        self.scroll_thumb_to(pane, rect, y - grab);
        // The thumb widens even when the press didn't scroll.
        self.schedule();
        true
    }

    /// Pointer motion while a scrollbar is dragged: the thumb follows it.
    pub(super) fn scrollbar_motion(&mut self) {
        let Some(d) = self.mouse.thumb else {
            return;
        };
        match self.pane_rect(d.pane) {
            Some(rect) => self.scroll_thumb_to(d.pane, rect, self.mouse.pos().1 - d.grab),
            None => self.mouse.thumb = None,
        }
    }

    /// The left release ends a scrollbar drag; the bar then lingers as after a scroll.
    /// True when one was on.
    pub(super) fn scrollbar_release(&mut self) -> bool {
        let Some(d) = self.mouse.thumb.take() else {
            return false;
        };
        self.mark_scrolled(d.pane);
        self.update_scrollbar_hover();
        self.schedule();
        true
    }

    /// Scroll pane `pane` at `rect` so its thumb's top is at `top`: a frame only on a change.
    fn scroll_thumb_to(&mut self, pane: PaneId, rect: Rect, top: i32) {
        let Some(p) = self.panes.get(&pane) else {
            return;
        };
        let mut term = p.term.lock();
        let grid = term.grid();
        let current = grid.display_offset();
        let target = offset_for_top(
            rect,
            grid.screen_lines(),
            grid.history_size(),
            top,
            self.scale,
        );
        let Some(target) = target.filter(|&t| t != current) else {
            return;
        };
        term.scroll_display(Scroll::Delta(target as i32 - current as i32));
        drop(term);
        self.mark_scrolled(pane);
        self.schedule();
    }

    /// Track which pane's scrollbar the pointer is over (its thumb widens): one frame on a
    /// change. Nothing is hovered during a drag or under a modal.
    pub(super) fn update_scrollbar_hover(&mut self) {
        let hover = if self.mouse.dragging() || self.modal_open() || !self.mouse.inside() {
            None
        } else {
            self.scrollbar_under_pointer().map(|(id, ..)| id)
        };
        if hover != self.mouse.thumb_hover {
            self.mouse.thumb_hover = hover;
            self.schedule();
        }
    }

    /// Whether pane `id`'s scrollbar is being dragged (it shows meanwhile, whatever the offset).
    pub(super) fn thumb_dragged(&self, id: PaneId) -> bool {
        self.mouse.thumb.is_some_and(|d| d.pane == id)
    }

    /// Whether pane `id`'s thumb is drawn wide: hovered or dragged.
    pub(super) fn thumb_wide(&self, id: PaneId) -> bool {
        self.thumb_dragged(id) || self.mouse.thumb_hover == Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grab_where_pressed_on_the_thumb_else_its_middle() {
        let thumb = Rect {
            x: 0,
            y: 100,
            w: 4,
            h: 40,
        };
        assert_eq!(grab_offset(thumb, 100), 0);
        assert_eq!(grab_offset(thumb, 139), 39);
        assert_eq!(grab_offset(thumb, 99), 20);
        assert_eq!(grab_offset(thumb, 140), 20);
        assert_eq!(grab_offset(thumb, 5), 20);
    }
}
