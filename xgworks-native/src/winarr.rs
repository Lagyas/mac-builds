//! Window ▸ Cascade / Tile Horizontally / Tile Vertically / Close All
//! (XGworks' MDI Window menu, 57650 / 57651 / 57652 / 42029).
//!
//! The editor windows (List, Piano Roll / Drum / Staff, Master Track, Mixer,
//! XG Editor, …) register themselves every frame; a request made in the menu
//! is applied one frame later from the list of the frame it was made in, so
//! every window knows its index and the count. Native windows are separate OS
//! windows and get viewport commands over the main window's area; on the web
//! they are windows inside the page and get a position and size for one frame.

use eframe::egui::{self, pos2, vec2, Context, Id, Rect};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Arrange {
    Cascade,
    /// One above the other (MFC "Tile Horizontally").
    TileH,
    /// Side by side (MFC "Tile Vertically").
    TileV,
}

#[derive(Clone, Default)]
struct DocList {
    frame: u64,
    cur: Vec<Id>,
    prev: Vec<Id>,
}

fn list_id() -> Id {
    Id::new("winarr_list")
}

fn req_id() -> Id {
    Id::new("winarr_req")
}

/// Ask for an arrangement of the editor windows (applied next frame).
pub fn request(ctx: &Context, a: Arrange) {
    let f = ctx.frame_nr() + 1;
    ctx.data_mut(|d| d.insert_temp(req_id(), (a, f)));
    ctx.request_repaint();
}

/// The rect of window `i` of `n` in `area`.
pub fn place(a: Arrange, i: usize, n: usize, area: Rect) -> Rect {
    let n = n.max(1);
    match a {
        Arrange::Cascade => {
            let step = 26.0;
            let size = vec2((area.width() * 0.72).max(320.0), (area.height() * 0.72).max(240.0));
            // wrap before a window leaves the area
            let fit = (((area.height() - size.y) / step).floor() as usize).max(1) + 1;
            let k = (i % fit) as f32;
            Rect::from_min_size(area.min + vec2(k * step, k * step), size)
        }
        Arrange::TileH | Arrange::TileV => {
            // the MFC grid: few windows in one column (row), more in a grid
            let s = (n as f32).sqrt().floor().max(1.0) as usize;
            let other = n.div_ceil(s);
            let (cols, rows) = if a == Arrange::TileH { (s, other) } else { (other, s) };
            // with Tile Horizontally the windows fill each column top to bottom
            let (c, r) = if a == Arrange::TileH { (i / rows, i % rows) } else { (i % cols, i / cols) };
            let w = area.width() / cols as f32;
            let h = area.height() / rows as f32;
            Rect::from_min_size(pos2(area.left() + c as f32 * w, area.top() + r as f32 * h), vec2(w, h))
        }
    }
}

/// Register an editor window this frame; returns its new rect when an
/// arrangement is due now.
pub fn doc_rect(ctx: &Context, wid: Id, area: Rect) -> Option<Rect> {
    let now = ctx.frame_nr();
    let list = ctx.data_mut(|d| {
        let l = d.get_temp_mut_or_default::<DocList>(list_id());
        if l.frame != now {
            l.prev = std::mem::take(&mut l.cur);
            l.frame = now;
        }
        l.cur.push(wid);
        l.prev.clone()
    });
    let (a, f) = ctx.data(|d| d.get_temp::<(Arrange, u64)>(req_id()))?;
    if f != now {
        return None;
    }
    let i = list.iter().position(|&w| w == wid)?;
    Some(place(a, i, list.len(), area))
}

/// The area the windows are arranged in: on the web the page below the
/// menu and tool bars, natively the main window (screen coordinates).
pub fn area(ctx: &Context) -> Rect {
    if ctx.embed_viewports() {
        let s = ctx.screen_rect();
        Rect::from_min_max(pos2(s.left(), s.top() + 64.0), pos2(s.right(), s.bottom() - 26.0))
    } else {
        ctx.input(|i| i.viewport().inner_rect).unwrap_or(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0)))
    }
}

/// Move a native window to `r` (outer position, inner size without the title bar).
pub fn apply_native(ctx: &Context, r: Rect) {
    const TITLE: f32 = 32.0;
    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(r.min));
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(r.width(), (r.height() - TITLE).max(100.0))));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_cover_the_area() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 900.0));
        // 3 windows tiled horizontally: one column, three rows
        let r: Vec<Rect> = (0..3).map(|i| place(Arrange::TileH, i, 3, area)).collect();
        assert_eq!(r[1], Rect::from_min_size(pos2(0.0, 300.0), vec2(1200.0, 300.0)));
        // vertically: three columns
        let r = place(Arrange::TileV, 2, 3, area);
        assert_eq!(r, Rect::from_min_size(pos2(800.0, 0.0), vec2(400.0, 900.0)));
        // 4 windows: a 2 x 2 grid both ways
        assert_eq!(place(Arrange::TileV, 3, 4, area), Rect::from_min_size(pos2(600.0, 450.0), vec2(600.0, 450.0)));
        assert_eq!(place(Arrange::TileH, 1, 4, area), Rect::from_min_size(pos2(0.0, 450.0), vec2(600.0, 450.0)));
        // cascade steps down and right
        let c = place(Arrange::Cascade, 2, 3, area);
        assert_eq!(c.min, pos2(52.0, 52.0));
    }
}
