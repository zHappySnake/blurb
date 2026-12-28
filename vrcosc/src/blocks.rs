//! Message text as it's edited: every variable is a block, a single character that the editor draws as a labelled box.
//!
//! What's saved and sent keeps the `{{Variable}}` and `[[optional]]` form of [`crate::template`]. A section with one
//! variable becomes one block together with the text around it; a section with more gets a handle at each end.

use crate::condition::{Condition, Test};
use crate::template;
use std::sync::Mutex;

/// The characters are private to this app. `fonts/blocks.ttf` has them, all empty and exactly as wide as the font size.
const FIRST: u32 = 0xF0000;
const COUNT: usize = 2048;
/// The handles around a part that hides together. With a condition, the first one is another character.
pub const OPEN: char = '\u{F0000}';
pub const CLOSE: char = '\u{F0001}';
const HANDLES: usize = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    /// What's after the `|`, for example a time zone.
    pub arg: Option<String>,
    pub hide: Option<Hide>,
}

/// A block that hides while there's no data, or also when a condition is met.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hide {
    pub condition: Option<Condition>,
    /// Text around it that hides too.
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug, PartialEq)]
enum Special {
    Block(Block),
    /// The first handle of a part with a condition.
    Open(Condition),
}

/// Every block there was since the app started, so that undo and the clipboard can bring them back.
static KNOWN: Mutex<Vec<Special>> = Mutex::new(Vec::new());

impl Special {
    fn of(c: char) -> Option<Self> {
        let i = (c as u32).checked_sub(FIRST)? as usize;
        KNOWN.lock().unwrap().get(i.checked_sub(HANDLES)?).cloned()
    }

    /// Equal ones have the same character. `None` once there are too many, which takes thousands of different ones.
    fn char(self) -> Option<char> {
        let mut known = KNOWN.lock().unwrap();
        let i = match known.iter().position(|k| *k == self) {
            Some(i) => i,
            None if known.len() + HANDLES < COUNT => {
                known.push(self);
                known.len() - 1
            }
            None => return None,
        };
        char::from_u32(FIRST + (i + HANDLES) as u32)
    }
}

/// The first handle of a part, which hides when the condition is met.
pub fn open_with(condition: Option<Condition>) -> Option<char> {
    condition.map_or(Some(OPEN), |c| Special::Open(c).char())
}

pub fn is_open(c: char) -> bool {
    c == OPEN || condition(c).is_some()
}

/// The condition of a first handle.
pub fn condition(c: char) -> Option<Condition> {
    match Special::of(c)? {
        Special::Open(condition) => Some(condition),
        Special::Block(_) => None,
    }
}

impl Block {
    fn new(expr: &str, hide: Option<Hide>) -> Self {
        let (name, arg) = expr.split_once('|').map_or((expr, None), |(name, arg)| (name, Some(arg.trim().to_owned())));
        Self { name: name.trim().to_owned(), arg, hide }
    }

    /// The block for a character, if it is one.
    pub fn of(c: char) -> Option<Self> {
        match Special::of(c)? {
            Special::Block(block) => Some(block),
            Special::Open(_) => None,
        }
    }

    fn char(&self) -> Option<char> {
        Special::Block(self.clone()).char()
    }

    pub fn expr(&self) -> String {
        match &self.arg {
            Some(arg) => format!("{}|{arg}", self.name),
            None => self.name.clone(),
        }
    }

    /// As it's saved.
    pub fn text(&self) -> String {
        match &self.hide {
            Some(Hide { condition, before, after }) => {
                let condition = condition.as_ref().map(Condition::text).unwrap_or_default();
                format!("[[{condition}{before}{{{{{}}}}}{after}]]", self.expr())
            }
            None => format!("{{{{{}}}}}", self.expr()),
        }
    }

    /// Without hiding by itself, for inside a part that already does.
    fn plain(&self) -> String {
        let Hide { before, after, .. } = self.hide.clone().unwrap_or_default();
        format!("{before}{{{{{}}}}}{after}", self.expr())
    }
}

/// Whether a character is drawn instead of written.
pub fn is_special(c: char) -> bool {
    (FIRST..FIRST + COUNT as u32).contains(&(c as u32))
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

/// Turn a saved text into one to edit.
pub fn to_display(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, section, after)) = template::next_section(rest) {
        variables(before, &mut out);
        let whole = section;
        let (condition, section) = Condition::split(section);
        match next_variable(section) {
            None if condition.is_some() => match open_with(condition) {
                Some(open) => out.extend([&open.to_string(), section, &CLOSE.to_string()]),
                None => out.extend(["[[", whole, "]]"]),
            },
            None => {
                out.push_str("[[");
                out.push_str(section);
                out.push_str("]]");
            }
            Some((start, expr, end)) => {
                let single = next_variable(end).is_none() && !section.contains('\n');
                match Block::new(expr, Some(Hide { condition: condition.clone(), before: start.into(), after: end.into() })).char().filter(|_| single) {
                    Some(c) => out.push(c),
                    None => {
                        out.push(open_with(condition).unwrap_or(OPEN));
                        variables(section, &mut out);
                        out.push(CLOSE);
                    }
                }
            }
        }
        rest = after;
    }
    variables(rest, &mut out);
    out
}

fn variables(text: &str, out: &mut String) {
    let mut rest = text;
    while let Some((before, expr, after)) = next_variable(rest) {
        out.push_str(before);
        let block = Block::new(expr, None);
        match block.char() {
            Some(c) => out.push(c),
            None => out.push_str(&block.text()),
        }
        rest = after;
    }
    out.push_str(rest);
}

/// Turn an edited text into one to save. A handle whose other half was deleted goes away too.
pub fn from_display(display: &str) -> String {
    let mut out = String::with_capacity(display.len());
    let mut rest = display;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        if is_open(c)
            && let Some((inside, next)) = after.split_once(CLOSE)
        {
            let has_block = inside.chars().any(|c| Block::of(c).is_some());
            let plain = |c| match Block::of(c) {
                Some(b) => b.plain(),
                None if is_open(c) => String::new(),
                None => c.to_string(),
            };
            let inside: String = inside.chars().map(plain).collect();
            let condition = condition(c).map(|c| c.text());
            // Without either there's nothing to hide for.
            let hides = has_block || condition.is_some();
            out += &if hides { format!("[[{}{inside}]]", condition.unwrap_or_default()) } else { inside };
            rest = next;
            continue;
        }
        match Block::of(c) {
            Some(b) => out += &b.text(),
            None if is_open(c) || c == CLOSE => {}
            None => out.push(c),
        }
        rest = after;
    }
    out
}

/// Bring an edited text into its usual form, for example after typing the last `}` of a variable. Returns it with
/// where the cursor goes, in characters.
pub fn tidy(display: &str, cursor: usize) -> (String, usize) {
    let new = to_display(&from_display(display));
    let same = display.chars().zip(new.chars()).take_while(|(a, b)| a == b).count();
    let (old_len, new_len) = (display.chars().count(), new.chars().count());
    let cursor = if cursor <= same { cursor } else { (new_len + cursor).saturating_sub(old_len).min(new_len) };
    (new, cursor)
}

/// Where the part around a character begins and ends, if it's in one that hides together.
pub fn group(display: &[char], at: usize) -> Option<(usize, usize)> {
    let open = display[..=at].iter().rposition(|&c| is_open(c))?;
    let close = open + display[open..].iter().position(|&c| c == CLOSE)?;
    (close >= at).then_some((open, close))
}

/// Put handles around the characters from `start` to `end`, for a part that hides. `None` if there's nothing in it, or
/// it would be in or around another such part.
pub fn wrap(display: &str, start: usize, end: usize) -> Option<String> {
    let mut chars: Vec<char> = display.chars().collect();
    let inside = chars.get(start..end).filter(|c| !c.is_empty())?;
    if inside.iter().any(|&c| is_open(c) || c == CLOSE) || group(&chars, start).is_some() {
        return None;
    }
    // Text alone needs a condition. The user fills in which.
    let has_block = inside.iter().any(|&c| Block::of(c).is_some());
    let open = open_with((!has_block).then(|| Condition::new("Time", Test::Above)))?;
    chars.insert(end, CLOSE);
    chars.insert(start, open);
    Some(chars.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(text: &str) -> usize {
        let display = to_display(text);
        assert_eq!(from_display(&display), text);
        display.chars().count()
    }

    #[test]
    fn blocks_are_one_character_and_keep_the_text() {
        assert_eq!(round_trip("hi {{Time}}!"), 5);
        assert_eq!(round_trip("{{Time|Europe/Berlin}}\n{{Nope}}"), 3);
        assert_eq!(round_trip("a[[❤ {{Heartbeat}} bpm]]b"), 3);
        assert_eq!(round_trip("[[{{Song}} by {{Artist}}]]"), 8);
        assert_eq!(round_trip("[[x\n{{Song}}]]"), 5);
        // Not variables, so they stay as they were written.
        for text in ["[[hi]]", "{{", "{{}}", "a }} b", "[[open", "{{a\nb}}", ""] {
            assert_eq!(to_display(text), text);
        }
        assert_eq!(round_trip("{{Ti {{Time}}"), 6);
    }

    #[test]
    fn same_blocks_share_a_character() {
        assert_eq!(to_display("{{Time}}"), to_display("{{ Time }}"));
        assert_ne!(to_display("{{Time}}"), to_display("{{Date}}"));
        let b = Block::of(to_display("[[a{{Time|UTC}}b]]").chars().next().unwrap()).unwrap();
        assert_eq!((b.name.as_str(), b.arg.as_deref(), b.hide), ("Time", Some("UTC"), Some(Hide { condition: None, before: "a".into(), after: "b".into() })));
        assert!(Block::of('x').is_none() && Block::of(OPEN).is_none());
    }

    #[test]
    fn conditions_are_kept() {
        assert_eq!(round_trip("[[hide if CPU above \"80\": a {{CPU}}%]]"), 1);
        assert_eq!(round_trip("[[hide if CPU above \"80\": {{CPU}} {{GPU}}]]"), 5);
        assert_eq!(round_trip("[[hide if Song is empty: hi]]"), 4);
        let display = to_display("[[hide if Song is empty: hi]]");
        assert_eq!(from_display(&display.replace(CLOSE, "")), "hi");
    }

    #[test]
    fn wraps_a_part() {
        let wrapped = |text: &str, start, end| wrap(&to_display(text), start, end).map(|d| from_display(&d));
        assert_eq!(wrapped("a {{Song}} b", 2, 5).as_deref(), Some("a [[{{Song}} b]]"));
        assert_eq!(wrapped("a b", 2, 3).as_deref(), Some("a [[hide if Time above \"\": b]]"));
        assert_eq!(wrapped("a b", 1, 1), None);
        assert_eq!(wrapped("[[{{Song}} {{Artist}}]] b", 1, 2), None);
        assert_eq!(wrapped("[[{{Song}} {{Artist}}]] b", 3, 7), None);
    }

    #[test]
    fn handles_only_work_in_pairs() {
        let both = to_display("[[{{Song}} {{Artist}}]]");
        let without = |c: char| from_display(&both.replace(c, ""));
        assert_eq!(without(OPEN), "{{Song}} {{Artist}}");
        assert_eq!(without(CLOSE), "{{Song}} {{Artist}}");
        // Nothing to hide for.
        assert_eq!(from_display(&format!("{OPEN}hi{CLOSE}")), "hi");
        // They can't be nested.
        let inner = to_display("[[a{{Song}}]]{{Artist}}");
        assert_eq!(from_display(&format!("{OPEN}{inner}{CLOSE}")), "[[a{{Song}}{{Artist}}]]");
        let chars: Vec<_> = format!("x{both}").chars().collect();
        assert_eq!(group(&chars, 0), None);
        assert_eq!(group(&chars, 2), Some((1, 5)));
    }

    #[test]
    fn tidying_keeps_the_cursor_in_place() {
        // Just typed the last brace, with text after it.
        let (new, cursor) = tidy("é {{Time}} x", 10);
        assert_eq!((new.chars().count(), cursor), (5, 3));
        assert_eq!(tidy("abc", 2), ("abc".into(), 2));
        // Deleted the first handle, with the cursor where it was.
        let display = format!("a{}", to_display("[[{{Song}} {{Artist}}]]").replace(OPEN, ""));
        assert_eq!(tidy(&display, 1).1, 1);
    }
}
