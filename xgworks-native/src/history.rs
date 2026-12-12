//! The song's edit history: one list of named steps shared by every window,
//! like XGworks' `CEditor` undo list (one per document; Menu.hlp "History").
//! Undo / Redo (Ctrl+Z / Ctrl+Y in any window) walk it; Edit ▸ History…
//! shows it: the steps done above the "---" line, the steps undone below.
//!
//! A step keeps what the song was before it: the whole song (Track View,
//! blocks, jobs …) or only the notes / events of the tracks it changed
//! (Piano Roll, Staff, Drum, List), which keeps the list small.

use xgworks_core::{EditNote, EditTrack, Event};

/// What a step restores.
#[derive(Clone, Debug)]
pub enum Snap {
    Song(Vec<EditTrack>),
    /// (track index, notes, other events) of the changed tracks.
    Tracks(Vec<(usize, Vec<EditNote>, Vec<Event>)>),
}

#[derive(Clone, Debug)]
pub struct Step {
    /// Name shown in the History dialog (XGworks' own names where it has one).
    pub name: String,
    pub snap: Snap,
}

impl Step {
    /// The whole song before the step.
    pub fn song(name: &str, song: &[EditTrack]) -> Step {
        Step { name: name.into(), snap: Snap::Song(song.to_vec()) }
    }
    /// Only the notes / events of `tracks` before the step.
    pub fn tracks(name: &str, song: &[EditTrack], tracks: impl IntoIterator<Item = usize>) -> Step {
        let mut ts: Vec<usize> = tracks.into_iter().collect();
        ts.sort_unstable();
        ts.dedup();
        let snap = ts.into_iter().filter_map(|ti| song.get(ti).map(|t| (ti, t.notes.clone(), t.others.clone()))).collect();
        Step { name: name.into(), snap: Snap::Tracks(snap) }
    }
}

/// Swap `snap` into the song; returns what was there (the inverse step).
fn swap(snap: Snap, song: &mut Vec<EditTrack>) -> Snap {
    match snap {
        Snap::Song(s) => Snap::Song(std::mem::replace(song, s)),
        Snap::Tracks(ts) => Snap::Tracks(
            ts.into_iter()
                .filter_map(|(ti, n, o)| {
                    let t = song.get_mut(ti)?;
                    Some((ti, std::mem::replace(&mut t.notes, n), std::mem::replace(&mut t.others, o)))
                })
                .collect(),
        ),
    }
}

#[derive(Default, Debug)]
pub struct History {
    /// Steps done, oldest first.
    pub undo: Vec<Step>,
    /// Steps undone, the next to redo last.
    pub redo: Vec<Step>,
}

impl History {
    /// Steps kept (XGworks has no limit; whole-song steps cost memory).
    pub const LIMIT: usize = 200;

    /// A new step: the steps undone before it are gone (as in XGworks).
    pub fn push(&mut self, step: Step) {
        self.undo.push(step);
        if self.undo.len() > Self::LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    pub fn undo_name(&self) -> Option<&str> {
        self.undo.last().map(|s| s.name.as_str())
    }

    pub fn redo_name(&self) -> Option<&str> {
        self.redo.last().map(|s| s.name.as_str())
    }

    /// Undo the last step; false when there is none.
    pub fn undo(&mut self, song: &mut Vec<EditTrack>) -> bool {
        let Some(s) = self.undo.pop() else { return false };
        let inv = swap(s.snap, song);
        self.redo.push(Step { name: s.name, snap: inv });
        true
    }

    /// Redo the step undone last; false when there is none.
    pub fn redo(&mut self, song: &mut Vec<EditTrack>) -> bool {
        let Some(s) = self.redo.pop() else { return false };
        let inv = swap(s.snap, song);
        self.undo.push(Step { name: s.name, snap: inv });
        true
    }

    /// The History dialog's lines: the steps done (oldest first), then the
    /// steps undone in the order they would be redone.
    pub fn lines(&self) -> (Vec<&str>, Vec<&str>) {
        (self.undo.iter().map(|s| s.name.as_str()).collect(), self.redo.iter().rev().map(|s| s.name.as_str()).collect())
    }

    /// History ▸ OK on a step done (index in `lines().0`): undo it and every
    /// step after it. On a step undone (index in `lines().1`): redo every
    /// step up to and including it. Returns how many steps were walked.
    pub fn go_to(&mut self, done: bool, index: usize, song: &mut Vec<EditTrack>) -> usize {
        let n = if done { self.undo.len().saturating_sub(index) } else { (index + 1).min(self.redo.len()) };
        for _ in 0..n {
            if done { self.undo(song) } else { self.redo(song) };
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(notes: &[u8]) -> Vec<EditTrack> {
        vec![EditTrack {
            notes: notes.iter().map(|&p| EditNote { tick: 0, dur: 10, pitch: p, vel: 100 }).collect(),
            ..Default::default()
        }]
    }

    fn pitches(s: &[EditTrack]) -> Vec<u8> {
        s[0].notes.iter().map(|n| n.pitch).collect()
    }

    #[test]
    fn undo_redo_and_go_to() {
        let mut s = song(&[]);
        let mut h = History::default();
        for (k, p) in [60u8, 62, 64].into_iter().enumerate() {
            h.push(if k == 1 { Step::song("Insert event", &s) } else { Step::tracks("Insert event", &s, [0]) });
            s[0].notes.push(EditNote { tick: 0, dur: 10, pitch: p, vel: 100 });
        }
        assert_eq!(h.lines().0.len(), 3);
        // OK on the 2nd step done: it and the 3rd are undone
        assert_eq!(h.go_to(true, 1, &mut s), 2);
        assert_eq!(pitches(&s), vec![60]);
        assert_eq!(h.lines(), (vec!["Insert event"], vec!["Insert event", "Insert event"]));
        // OK on the first step undone: only it is redone
        assert_eq!(h.go_to(false, 0, &mut s), 1);
        assert_eq!(pitches(&s), vec![60, 62]);
        assert!(h.redo(&mut s));
        assert_eq!(pitches(&s), vec![60, 62, 64]);
        assert!(!h.redo(&mut s));
        // a new step drops what was undone
        h.undo(&mut s);
        h.push(Step::tracks("Delete event", &s, [0]));
        assert!(h.redo.is_empty());
        assert_eq!(h.undo_name(), Some("Delete event"));
    }

    #[test]
    fn limit() {
        let mut s = song(&[60]);
        let mut h = History::default();
        for _ in 0..History::LIMIT + 5 {
            h.push(Step::tracks("x", &s, [0]));
        }
        assert_eq!(h.undo.len(), History::LIMIT);
        while h.undo(&mut s) {}
        assert_eq!(pitches(&s), vec![60]);
    }
}
