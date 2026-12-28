//! A message as it's put together: lines of pieces, which are text or live info.
//!
//! What's saved and sent keeps the `{{Variable}}` and `[[optional]]` form of [`crate::template`].

use crate::condition::Condition;
use crate::template;

/// Hides while there's no data, and also when the condition is met if there is one.
pub type Rule = Option<Condition>;

#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Text(String),
    Info(Info),
    Group(Group),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub name: String,
    /// What's after the `|`, for example a time zone.
    pub arg: Option<String>,
    /// Only outside lines that hide as a whole.
    pub hide: Option<Hide>,
}

/// Live info that hides by itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hide {
    pub condition: Rule,
    /// Text around it that hides too.
    pub before: String,
    pub after: String,
}

/// Any other part of a line that hides together, in its saved form. Only from older or typed messages, since the app
/// hides lines or single pieces.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub rule: Rule,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub hide: Option<Rule>,
    pub pieces: Vec<Piece>,
}

fn section(rule: &Rule, inside: &str) -> String {
    format!("[[{}{inside}]]", rule.as_ref().map(Condition::text).unwrap_or_default())
}

impl Info {
    fn new(expr: &str, hide: Option<Hide>) -> Self {
        let (name, arg) = expr.split_once('|').map_or((expr, None), |(name, arg)| (name, Some(arg.trim().to_owned())));
        Self { name: name.trim().to_owned(), arg, hide }
    }

    pub fn expr(&self) -> String {
        match &self.arg {
            Some(arg) => format!("{}|{arg}", self.name),
            None => self.name.clone(),
        }
    }

    /// As it's saved, without hiding by itself.
    pub fn plain(&self) -> String {
        let Hide { before, after, .. } = self.hide.clone().unwrap_or_default();
        format!("{before}{{{{{}}}}}{after}", self.expr())
    }

    /// As it's saved.
    pub fn text(&self) -> String {
        self.hide.as_ref().map_or(self.plain(), |h| section(&h.condition, &self.plain()))
    }
}

impl Group {
    pub fn text(&self) -> String {
        section(&self.rule, &self.text)
    }
}

impl Line {
    pub fn has_info(&self) -> bool {
        self.pieces.iter().any(|p| !matches!(p, Piece::Text(_)))
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.iter().all(|p| matches!(p, Piece::Text(t) if t.is_empty()))
    }

    /// Everything in it that isn't text, in order.
    pub fn chips(&self) -> impl Iterator<Item = &Piece> {
        self.pieces.iter().filter(|p| !matches!(p, Piece::Text(_)))
    }

    /// Join text next to other text, and leave out empty text.
    pub fn tidy(&mut self) {
        for piece in std::mem::take(&mut self.pieces) {
            match (self.pieces.last_mut(), piece) {
                (_, Piece::Text(t)) if t.is_empty() => {}
                (Some(Piece::Text(last)), Piece::Text(t)) => last.push_str(&t),
                (_, piece) => self.pieces.push(piece),
            }
        }
    }

    /// Add live info at the end, with a space before it unless there's something it belongs right after.
    pub fn add_info(&mut self, info: Piece) {
        self.tidy();
        let space = match self.pieces.last() {
            Some(Piece::Text(t)) => !t.ends_with(|c: char| c.is_whitespace() || "([/\"'#$€£+-~".contains(c)),
            Some(_) => true,
            None => false,
        };
        if space {
            self.pieces.push(Piece::Text(" ".into()));
        }
        self.pieces.push(info);
        self.tidy();
    }

    /// As it's saved.
    pub fn text(&self) -> String {
        match &self.hide {
            // Without live info there's nothing to be empty.
            Some(rule) if rule.is_some() || self.has_info() => {
                let inside = self.pieces.iter().map(|p| match p {
                    // This would end it early.
                    Piece::Text(t) => t.replace("]]", "]"),
                    Piece::Info(i) => i.plain(),
                    Piece::Group(g) => g.text.clone(),
                });
                section(rule, &inside.collect::<String>())
            }
            _ => {
                let text = |p: &Piece| match p {
                    Piece::Text(t) => t.clone(),
                    Piece::Info(i) => i.text(),
                    Piece::Group(g) => g.text(),
                };
                self.pieces.iter().map(text).collect()
            }
        }
    }
}

/// As it's saved.
pub fn to_text(lines: &[Line]) -> String {
    lines.iter().map(Line::text).collect::<Vec<_>>().join("\n")
}

/// Split at the first `{{variable}}` into the text before, inside and after it.
fn next_variable(text: &str) -> Option<(&str, &str, &str)> {
    let mut from = 0;
    while let Some(open) = text[from..].find("{{").map(|i| from + i) {
        let inside = &text[open + 2..];
        let close = inside.find("}}")?;
        let expr = &inside[..close];
        if !expr.trim().is_empty() && !expr.contains(['{', '}', '\n']) {
            return Some((&text[..open], expr, &inside[close + 2..]));
        }
        // Not one, but another may start right in it.
        from = open + 1;
    }
    None
}

pub fn has_variable(text: &str) -> bool {
    next_variable(text).is_some()
}

/// Add text without anything special in it.
fn words(text: &str, lines: &mut Vec<Line>) {
    for (i, part) in text.split('\n').enumerate() {
        if i > 0 {
            lines.push(Line::default());
        }
        if let Some(line) = lines.last_mut() {
            line.pieces.push(Piece::Text(part.to_owned()));
        }
    }
}

fn variables(text: &str, lines: &mut Vec<Line>) {
    let mut rest = text;
    while let Some((before, expr, after)) = next_variable(rest) {
        words(before, lines);
        if let Some(line) = lines.last_mut() {
            line.pieces.push(Piece::Info(Info::new(expr, None)));
        }
        rest = after;
    }
    words(rest, lines);
}

/// Take a saved message apart. There's always at least one line.
pub fn parse(text: &str) -> Vec<Line> {
    let mut lines = vec![Line::default()];
    let mut rest = text;
    while let Some((before, section, after)) = template::next_section(rest) {
        variables(before, &mut lines);
        let (rule, inside) = Condition::split(section);
        if rule.is_none() && next_variable(inside).is_none() {
            words(&format!("[[{section}]]"), &mut lines);
        } else if let Some(line) = lines.last_mut() {
            line.pieces.push(Piece::Group(Group { rule, text: inside.to_owned() }));
        }
        rest = after;
    }
    variables(rest, &mut lines);

    for line in &mut lines {
        line.tidy();
        if let [Piece::Group(g)] = &line.pieces[..]
            && !g.text.contains('\n')
        {
            let mut inside = vec![Line::default()];
            variables(&g.text, &mut inside);
            *line = Line { hide: Some(g.rule.clone()), pieces: inside.remove(0).pieces };
            line.tidy();
            continue;
        }
        for piece in &mut line.pieces {
            if let Piece::Group(g) = piece
                && !g.text.contains('\n')
                && let Some((before, expr, after)) = next_variable(&g.text)
                && next_variable(after).is_none()
            {
                let hide = Hide { condition: g.rule.clone(), before: before.into(), after: after.into() };
                *piece = Piece::Info(Info::new(expr, Some(hide)));
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many pieces each line has, after checking that nothing gets lost.
    fn counts(text: &str) -> Vec<usize> {
        let lines = parse(text);
        assert_eq!(to_text(&lines), text);
        lines.iter().map(|l| l.pieces.len()).collect()
    }

    #[test]
    fn takes_messages_apart_and_back() {
        assert_eq!(counts(""), [0]);
        assert_eq!(counts("hi {{Time}}!"), [3]);
        assert_eq!(counts("{{Time|Europe/Berlin}}\n\n{{Nope}} x"), [1, 0, 2]);
        assert_eq!(counts("{{Song}}{{Artist}}"), [2]);
        assert_eq!(counts("{{Ti {{Time}}"), [2]);
        // Not live info, so they stay as they were written.
        for text in ["[[hi]]", "{{", "{{}}", "a }} b", "[[open", "a [[b]] c"] {
            assert_eq!(parse(text), [Line { hide: None, pieces: vec![Piece::Text(text.into())] }]);
        }
        assert_eq!(counts("[[a\nb]]"), [1, 1]);
    }

    #[test]
    fn a_line_in_brackets_hides_as_a_whole() {
        let lines = parse("x\n[[❤ {{Heartbeat}} bpm]]\n[[hide if Song is empty: hi]]");
        assert_eq!(lines[0].hide, None);
        assert_eq!((lines[1].hide.clone(), lines[1].pieces.len()), (Some(None), 3));
        assert!(matches!(lines[2].hide, Some(Some(_))));
        assert_eq!(counts("[[hide if CPU above \"8\": {{Song}} by {{Artist}}]]"), [3]);
        // Can't hide while empty without anything that could be, and can't end early.
        assert_eq!(Line { hide: Some(None), pieces: vec![Piece::Text("a".into())] }.text(), "a");
        let info = Piece::Info(Info::new("Song", None));
        assert_eq!(Line { hide: Some(None), pieces: vec![Piece::Text("]]".into()), info] }.text(), "[[]{{Song}}]]");
    }

    #[test]
    fn parts_of_a_line_keep_hiding() {
        assert_eq!(counts("a[[ ❤ {{Heartbeat}}]]b"), [3]);
        let line = parse("a[[ ❤ {{Heartbeat}}]]").remove(0);
        let Piece::Info(info) = &line.pieces[1] else { panic!("{line:?}") };
        assert_eq!(info.hide, Some(Hide { condition: None, before: " ❤ ".into(), after: String::new() }));
        assert_eq!(counts("a [[{{Song}} by {{Artist}}]]"), [2]);
        assert_eq!(counts("a [[hide if CPU is empty: b]]"), [2]);
        // Over several lines.
        assert_eq!(counts("[[x\n{{Song}}]]"), [1]);
    }

    #[test]
    fn adds_live_info_with_a_space() {
        let add = |text: &str| {
            let mut line = parse(text).remove(0);
            line.add_info(Piece::Info(Info::new("CPU", None)));
            line.text()
        };
        assert_eq!(add(""), "{{CPU}}");
        assert_eq!(add("CPU"), "CPU {{CPU}}");
        assert_eq!(add("CPU "), "CPU {{CPU}}");
        assert_eq!(add("("), "({{CPU}}");
        assert_eq!(add("{{GPU}}"), "{{GPU}} {{CPU}}");
    }
}
