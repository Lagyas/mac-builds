//! Link blocks (Track.hlp "リンクブロック機能"): a block with no data of its
//! own that always plays the real block it was made from — change the real
//! block and every link of it changes too. In an .XWS a placement (CBlk) of
//! type 1 owns its S4WB event stream (CRealBlk); a link is a placement of
//! type 2 pointing at the same S4WB index (`CSmf::LoadS4wTrkData`,
//! `CEditor::UndoBlkReal` sets 2 back). Links are shown with an arrow and
//! one more star for each one made (`*`, `**`, …), they can be moved,
//! copied and linked again (still to the real block), not edited; Realize
//! makes one a real block.
//!
//! Here the events of a link are kept on its track like any block's (so
//! everything plays and draws them), and `sync_links` copies the real
//! block's content into every link after each edit.

use crate::{EditBlock, EditNote, EditTrack, Event};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlockLink {
    /// The real block's `uid`.
    pub src: u32,
    /// The number of stars shown (1 = the first link made).
    pub stars: u8,
    /// The content it was given last (relative ticks), to notice an edit
    /// made to the link itself.
    pub last: Option<Vec<Event>>,
}

/// The block that owns an event at tick `t`: the last one starting at or
/// before it, else the first (as `write_xws` saves).
fn owner(blocks: &[EditBlock], t: u32) -> usize {
    blocks.iter().rposition(|b| b.start <= t).unwrap_or(0)
}

fn sort_key(e: &Event) -> (u32, String) {
    (e.t(), format!("{e:?}"))
}

/// Block `bi`'s events, ticks relative to its start, in a fixed order
/// (notes on channel 0).
pub fn content(t: &EditTrack, bi: usize) -> Vec<Event> {
    let Some(b) = t.blocks.get(bi) else { return Vec::new() };
    let mut out: Vec<Event> = Vec::new();
    for n in &t.notes {
        if owner(&t.blocks, n.tick) == bi {
            out.push(Event::Note { t: n.tick.wrapping_sub(b.start), ch: 0, note: n.pitch, vel: n.vel, gate: n.dur });
        }
    }
    for e in &t.others {
        if owner(&t.blocks, e.t()) == bi {
            out.push(e.shifted(0u32.wrapping_sub(b.start)));
        }
    }
    out.sort_by_cached_key(sort_key);
    out
}

/// Block `bi`'s events replaced by `evs` (relative ticks).
pub fn set_content(t: &mut EditTrack, bi: usize, evs: &[Event]) {
    let Some(start) = t.blocks.get(bi).map(|b| b.start) else { return };
    let blocks = t.blocks.clone();
    t.notes.retain(|n| owner(&blocks, n.tick) != bi);
    t.others.retain(|e| owner(&blocks, e.t()) != bi);
    for e in evs {
        match e.shifted(start) {
            Event::Note { t: tk, note, vel, gate, .. } => t.notes.push(EditNote { tick: tk, dur: gate, pitch: note, vel }),
            other => t.others.push(other),
        }
    }
    t.notes.sort_by_key(|n| n.tick);
    t.others.sort_by_key(|e| e.t());
}

/// A uid no block has yet.
pub fn next_uid(tracks: &[EditTrack]) -> u32 {
    tracks.iter().flat_map(|t| &t.blocks).map(|b| b.uid).max().unwrap_or(0) + 1
}

/// Where the real block `uid` is.
pub fn find_real(tracks: &[EditTrack], uid: u32) -> Option<(usize, usize)> {
    if uid == 0 {
        return None;
    }
    tracks.iter().enumerate().find_map(|(ti, t)| t.blocks.iter().position(|b| b.link.is_none() && b.uid == uid).map(|bi| (ti, bi)))
}

/// How many links point at the real block `uid`.
pub fn link_count(tracks: &[EditTrack], uid: u32) -> usize {
    tracks.iter().flat_map(|t| &t.blocks).filter(|b| b.link.as_ref().is_some_and(|l| l.src == uid)).count()
}

/// A link of block (ti, bi) at tick `at` on track `to` (a link of a link
/// points at the same real block); returns its index there.
pub fn make_link(tracks: &mut [EditTrack], ti: usize, bi: usize, to: usize, at: u32) -> Option<usize> {
    let b = tracks.get(ti)?.blocks.get(bi)?.clone();
    let src = match &b.link {
        Some(l) => l.src,
        None => {
            if b.uid == 0 {
                let u = next_uid(tracks);
                tracks[ti].blocks[bi].uid = u;
            }
            tracks[ti].blocks[bi].uid
        }
    };
    let (rt, rb) = find_real(tracks, src)?;
    let evs = content(&tracks[rt], rb);
    let stars = tracks.iter().flat_map(|t| &t.blocks).filter_map(|x| x.link.as_ref()).filter(|l| l.src == src).map(|l| l.stars).max().unwrap_or(0).saturating_add(1);
    let len = b.end.saturating_sub(b.start).max(1);
    let t = tracks.get_mut(to)?;
    let nb = EditBlock { name: b.name.clone(), start: at, end: at + len, raw: Vec::new(), uid: 0, link: Some(BlockLink { src, stars, last: Some(evs.clone()) }) };
    let k = t.blocks.iter().position(|x| x.start > at).unwrap_or(t.blocks.len());
    t.blocks.insert(k, nb);
    set_content(t, k, &evs);
    Some(k)
}

/// Realize: the link becomes a real block with the data it shows.
pub fn realize(t: &mut EditTrack, bi: usize) {
    if let Some(b) = t.blocks.get_mut(bi) {
        b.link = None;
        b.uid = 0;
    }
}

/// What `sync_links` did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Synced {
    /// Links that had been edited themselves (the edit is undone).
    pub edited: usize,
    /// Links whose real block is gone (deleted with it, as XGworks does:
    /// "Some Link Blocks may be deleted").
    pub removed: usize,
}

/// Every link given its real block's content again; links of a deleted
/// real block go too; a pasted link gets the next star count.
pub fn sync_links(tracks: &mut [EditTrack]) -> Synced {
    // a real block's uid is its own (copies of it get none)
    let mut seen = std::collections::HashSet::new();
    for t in tracks.iter_mut() {
        for b in &mut t.blocks {
            if b.link.is_none() && b.uid != 0 && !seen.insert(b.uid) {
                b.uid = 0;
            }
        }
    }
    let mut out = Synced::default();
    // links of a real block that is gone
    let orphans: Vec<(usize, usize)> = (0..tracks.len())
        .flat_map(|ti| (0..tracks[ti].blocks.len()).map(move |bi| (ti, bi)))
        .filter(|&(ti, bi)| tracks[ti].blocks[bi].link.as_ref().is_some_and(|l| find_real(tracks, l.src).is_none()))
        .collect();
    for &(ti, bi) in orphans.iter().rev() {
        set_content(&mut tracks[ti], bi, &[]);
        tracks[ti].blocks.remove(bi);
        out.removed += 1;
    }
    // star counts: one more for each link of the same real block
    let mut used: std::collections::HashSet<(u32, u8)> = std::collections::HashSet::new();
    for t in tracks.iter_mut() {
        for b in &mut t.blocks {
            if let Some(l) = b.link.as_mut() {
                if l.stars == 0 || !used.insert((l.src, l.stars)) {
                    l.stars = 0;
                }
            }
        }
    }
    for ti in 0..tracks.len() {
        for bi in 0..tracks[ti].blocks.len() {
            if let Some(src) = tracks[ti].blocks[bi].link.as_ref().filter(|l| l.stars == 0).map(|l| l.src) {
                let n = used.iter().filter(|u| u.0 == src).map(|u| u.1).max().unwrap_or(0).saturating_add(1);
                used.insert((src, n));
                if let Some(l) = tracks[ti].blocks[bi].link.as_mut() {
                    l.stars = n;
                }
            }
        }
    }
    for ti in 0..tracks.len() {
        for bi in 0..tracks[ti].blocks.len() {
            let Some(l) = tracks[ti].blocks[bi].link.clone() else { continue };
            let Some((rt, rb)) = find_real(tracks, l.src) else { continue };
            let want = content(&tracks[rt], rb);
            let own = content(&tracks[ti], bi);
            if l.last.as_ref().is_some_and(|last| *last != own) && own != want {
                out.edited += 1;
            }
            if own != want {
                set_content(&mut tracks[ti], bi, &want);
            }
            if let Some(x) = tracks[ti].blocks[bi].link.as_mut() {
                x.last = Some(want);
            }
        }
    }
    out
}

/// What a block's name shows: a link's arrow and stars before it.
pub fn label(b: &EditBlock) -> String {
    match &b.link {
        Some(l) => format!("→{} {}", "*".repeat(l.stars.max(1) as usize), b.name),
        None => b.name.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song() -> Vec<EditTrack> {
        let mut t = EditTrack { name: "A".into(), ..Default::default() };
        t.blocks.push(EditBlock { name: "Verse".into(), start: 0, end: 1920, raw: vec![], uid: 0, link: None });
        t.notes.push(EditNote { tick: 0, dur: 480, pitch: 60, vel: 100 });
        t.notes.push(EditNote { tick: 960, dur: 480, pitch: 64, vel: 100 });
        vec![t, EditTrack { name: "B".into(), ..Default::default() }]
    }

    #[test]
    fn links_follow_their_real_block_and_survive_save() {
        let mut s = song();
        let k = make_link(&mut s, 0, 0, 0, 1920).unwrap();
        assert_eq!(k, 1);
        assert_eq!(s[0].notes.len(), 4);
        // a link of the link: still the real block, two stars, on track B
        let k2 = make_link(&mut s, 0, 1, 1, 3840).unwrap();
        assert_eq!((label(&s[0].blocks[1]), label(&s[1].blocks[k2])), ("→* Verse".to_string(), "→** Verse".to_string()));
        // the real block changes: so do the links
        s[0].notes[1].pitch = 67;
        assert_eq!(sync_links(&mut s), Synced::default());
        assert_eq!(s[0].notes.iter().filter(|n| n.pitch == 67).count(), 2);
        assert_eq!(s[1].notes.iter().map(|n| (n.tick, n.pitch)).collect::<Vec<_>>(), vec![(3840, 60), (4800, 67)]);
        // an edit of a link itself is undone and reported
        s[1].notes[0].vel = 1;
        assert_eq!(sync_links(&mut s).edited, 1);
        assert_eq!(s[1].notes[0].vel, 100);
        // the file: one S4WB for the three blocks, the links of type 2
        let x = crate::write_xws(&s, 480);
        let n_s4wb = crate::iter_chunks(&x).iter().filter(|c| &c.tag == b"S4WB").count();
        let (t2, _) = crate::edit_model(&x);
        let blocks: Vec<&EditBlock> = t2.iter().flat_map(|t| &t.blocks).collect();
        assert_eq!(blocks.iter().filter(|b| b.link.is_some()).count(), 2);
        assert_eq!(blocks.iter().filter_map(|b| b.raw.first()).filter(|&&r| r == 2).count(), 2);
        let real_uid = blocks.iter().find(|b| b.link.is_none() && b.name == "Verse").unwrap().uid;
        assert!(blocks.iter().filter_map(|b| b.link.as_ref()).all(|l| l.src == real_uid));
        assert_eq!(t2.iter().map(|t| t.notes.len()).sum::<usize>(), 6);
        // the conductor row and track A's and B's own blocks
        assert!(n_s4wb <= 3, "{n_s4wb}");
        // realize: its own data from now on
        let mut s3 = t2.clone();
        let (ti, bi) = s3.iter().enumerate().find_map(|(ti, t)| t.blocks.iter().position(|b| b.link.is_some()).map(|bi| (ti, bi))).unwrap();
        realize(&mut s3[ti], bi);
        s3[ti].notes.iter_mut().for_each(|n| n.vel = 5);
        sync_links(&mut s3);
        assert!(s3[ti].notes.iter().any(|n| n.vel == 5));
        // the real block deleted: its links go with it
        let mut s4 = t2.clone();
        let (rt, rb) = find_real(&s4, real_uid).unwrap();
        set_content(&mut s4[rt], rb, &[]);
        s4[rt].blocks.remove(rb);
        assert_eq!(sync_links(&mut s4).removed, 2);
        assert_eq!(s4.iter().map(|t| t.notes.len()).sum::<usize>(), 0);
        // a pasted copy of a link: the next star
        let mut s5 = t2.clone();
        let (lt, lb) = s5.iter().enumerate().find_map(|(ti, t)| t.blocks.iter().position(|b| b.link.is_some()).map(|bi| (ti, bi))).unwrap();
        let mut copy = s5[lt].blocks[lb].clone();
        copy.start += 9600;
        copy.end += 9600;
        s5[lt].blocks.push(copy);
        sync_links(&mut s5);
        let mut st: Vec<u8> = s5.iter().flat_map(|t| &t.blocks).filter_map(|b| b.link.as_ref().map(|l| l.stars)).collect();
        st.sort();
        assert_eq!(st, vec![1, 2, 3]);
    }
}
