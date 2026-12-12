//! Help ▸ Contents (F1) / Search Topic: XGWorks NextGen's own help (the
//! original's WinHelp files are Japanese and do not open on today's
//! systems). The text is `assets/help.md`: "# " chapters, "## " topics,
//! paragraphs, "- " bullets and **bold**. Contents on the left, the search
//! field above it; the topic on the right with the search words marked.

use eframe::egui::{self, text::LayoutJob, Color32, FontId, TextFormat};

const HELP: &str = include_str!("../assets/help.md");

#[derive(Clone, Debug, PartialEq)]
pub struct Topic {
    pub chapter: String,
    pub title: String,
    pub body: Vec<String>,
}

/// The topics of the help text, in order.
pub fn topics(text: &str) -> Vec<Topic> {
    let mut out: Vec<Topic> = Vec::new();
    let mut chapter = String::new();
    for line in text.lines() {
        let line = line.trim_end();
        if let Some(t) = line.strip_prefix("## ") {
            out.push(Topic { chapter: chapter.clone(), title: t.trim().to_string(), body: Vec::new() });
        } else if let Some(c) = line.strip_prefix("# ") {
            chapter = c.trim().to_string();
        } else if let Some(t) = out.last_mut() {
            if !(line.is_empty() && t.body.last().is_none_or(|l| l.is_empty())) {
                t.body.push(line.to_string());
            }
        }
    }
    for t in &mut out {
        while t.body.last().is_some_and(|l| l.is_empty()) {
            t.body.pop();
        }
    }
    out
}

/// How often `query` (all its words, case-insensitive) occurs in the topic;
/// 0 when a word is missing.
pub fn hits(t: &Topic, query: &str) -> usize {
    let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
    if words.is_empty() {
        return 0;
    }
    let text = format!("{}\n{}", t.title, t.body.join("\n")).to_lowercase();
    let mut n = 0;
    for w in &words {
        let c = text.matches(w.as_str()).count();
        if c == 0 {
            return 0;
        }
        n += c;
    }
    n
}

pub struct HelpState {
    topics: Vec<Topic>,
    sel: usize,
    query: String,
    focus_search: bool,
}

impl HelpState {
    /// `search`: open with the search field focused (Help ▸ Search Topic).
    pub fn new(search: bool) -> Self {
        HelpState { topics: topics(HELP), sel: 0, query: String::new(), focus_search: search }
    }

    pub fn search(&mut self) {
        self.focus_search = true;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.style_mut().visuals = egui::Visuals::light();
        egui::SidePanel::left("help_contents").resizable(true).default_width(240.0).show_inside(ui, |ui| {
            ui.add_space(4.0);
            let r = ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Search…").desired_width(f32::INFINITY));
            if std::mem::take(&mut self.focus_search) {
                r.request_focus();
            }
            ui.add_space(4.0);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let q = self.query.trim().to_string();
                if q.is_empty() {
                    let mut chapter = "";
                    for (i, t) in self.topics.iter().enumerate() {
                        if t.chapter != chapter {
                            chapter = &t.chapter;
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(chapter).strong());
                        }
                        if ui.selectable_label(self.sel == i, format!("   {}", t.title)).clicked() {
                            self.sel = i;
                        }
                    }
                } else {
                    let mut found: Vec<(usize, usize)> = self.topics.iter().enumerate().map(|(i, t)| (i, hits(t, &q))).filter(|x| x.1 > 0).collect();
                    found.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
                    ui.label(egui::RichText::new(format!("{} topic(s)", found.len())).small());
                    for (i, n) in found {
                        if ui.selectable_label(self.sel == i, format!("{}  ({n})", self.topics[i].title)).clicked() {
                            self.sel = i;
                        }
                    }
                }
            });
        });
        egui::CentralPanel::default().show_inside(ui, |ui| {
            let Some(t) = self.topics.get(self.sel) else { return };
            egui::ScrollArea::vertical().auto_shrink([false, false]).id_source(("help_topic", self.sel)).show(ui, |ui| {
                ui.label(egui::RichText::new(&t.chapter).small().color(Color32::from_gray(110)));
                ui.heading(&t.title);
                ui.add_space(6.0);
                let words: Vec<String> = self.query.split_whitespace().map(|w| w.to_lowercase()).collect();
                for line in &t.body {
                    if line.is_empty() {
                        ui.add_space(6.0);
                    } else if let Some(b) = line.strip_prefix("- ") {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_space(10.0);
                            ui.label("•");
                            ui.label(layout(b, &words, ui.available_width()));
                        });
                    } else {
                        ui.label(layout(line, &words, ui.available_width()));
                    }
                }
            });
        });
    }
}

/// One line with **bold** spans and the search words marked yellow.
fn layout(line: &str, words: &[String], width: f32) -> LayoutJob {
    let mut job = LayoutJob { wrap: egui::text::TextWrapping { max_width: width, ..Default::default() }, ..Default::default() };
    let lower = line.to_lowercase();
    // byte ranges to mark (lower-casing keeps these texts' byte lengths for ASCII search words)
    let mut marks: Vec<(usize, usize)> = Vec::new();
    for w in words {
        if w.is_empty() || lower.len() != line.len() {
            continue;
        }
        let mut from = 0;
        while let Some(i) = lower[from..].find(w.as_str()) {
            marks.push((from + i, from + i + w.len()));
            from += i + w.len();
        }
    }
    let mut bold = false;
    let mut i = 0;
    let bytes = line.as_bytes();
    let mut seg_start = 0;
    let push = |job: &mut LayoutJob, a: usize, b: usize, bold: bool| {
        // split [a, b) at the marks
        let mut cuts = vec![a, b];
        for &(m0, m1) in &marks {
            for c in [m0, m1] {
                if c > a && c < b {
                    cuts.push(c);
                }
            }
        }
        cuts.sort_unstable();
        cuts.dedup();
        for w in cuts.windows(2) {
            let (s, e) = (w[0], w[1]);
            let marked = marks.iter().any(|&(m0, m1)| s >= m0 && e <= m1);
            // **bold**: black (the default font has no bold face), the rest dark grey
            let fmt = TextFormat {
                font_id: FontId::proportional(14.0),
                color: if bold { Color32::BLACK } else { Color32::from_gray(70) },
                background: if marked { Color32::from_rgb(255, 230, 90) } else { Color32::TRANSPARENT },
                ..Default::default()
            };
            job.append(&line[s..e], 0.0, fmt);
        }
    };
    while i < bytes.len() {
        if bytes[i..].starts_with(b"**") {
            push(&mut job, seg_start, i, bold);
            bold = !bold;
            i += 2;
            seg_start = i;
        } else {
            i += 1;
        }
    }
    push(&mut job, seg_start, bytes.len(), bold);
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_topics_and_search() {
        let t = topics(HELP);
        assert!(t.len() >= 30, "{} topics", t.len());
        assert!(t.iter().all(|x| !x.chapter.is_empty() && !x.body.is_empty()), "every topic in a chapter, with text");
        let titles: Vec<&str> = t.iter().map(|x| x.title.as_str()).collect();
        for want in ["Edit menu", "Blocks", "Piano Roll", "Record / Play settings", "Undo and History", "Keyboard shortcuts"] {
            assert!(titles.contains(&want), "{want}");
        }
        let undo = t.iter().find(|x| x.title == "Undo and History").unwrap();
        assert!(hits(undo, "delete all") > 0);
        assert_eq!(hits(undo, "delete zebra"), 0);
        assert!(t.iter().filter(|x| hits(x, "punch") > 0).count() >= 2);
    }

    #[test]
    fn bold_and_marks() {
        let job = layout("a **bold** word", &["word".into()], 400.0);
        let text: String = job.sections.iter().map(|s| &job.text[s.byte_range.clone()]).collect();
        assert_eq!(text, "a bold word");
        assert!(job.sections.iter().any(|s| &job.text[s.byte_range.clone()] == "word" && s.format.background != Color32::TRANSPARENT));
    }
}
