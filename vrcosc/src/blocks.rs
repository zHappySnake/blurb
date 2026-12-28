//! Message text as it's edited: every variable is a block, a single character that the editor draws as a labelled box.
//!
//! What's saved and sent keeps the `{{Variable}}` and `[[optional]]` form of [`crate::template`]. A section with one
//! variable becomes one block together with the text around it; a section with more gets a handle at each end.

use crate::template;
use std::sync::Mutex;

/// The characters are private to this app. `fonts/blocks.ttf` has them, all empty and exactly as wide as the font size.
const FIRST: u32 = 0xF0000;
const COUNT: usize = 2048;
/// The handles around a part that hides together.
pub const OPEN: char = '\u{F0000}';
pub const CLOSE: char = '\u{F0001}';
const HANDLES: usize = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    /// What's after the `|`, for example a time zone.
    pub arg: Option<String>,
    /// Hidden while there's no data, with this text before and after it.
    pub hide: Option<(String, String)>,
}

/// Every block there was since the app started, so that undo and the clipboard can bring them back.
static KNOWN: Mutex<Vec<Block>> = Mutex::new(Vec::new());

impl Block {
    fn new(expr: &str, hide: Option<(&str, &str)>) -> Self {
        let (name, arg) = expr.split_once('|').map_or((expr, None), |(name, arg)| (name, Some(arg.trim().to_owned())));
        Self { name: name.trim().to_owned(), arg, hide: hide.map(|(a, b)| (a.to_owned(), b.to_owned())) }
    }

    /// The block for a character, if it is one.
    pub fn of(c: char) -> Option<Self> {
        let i = (c as u32).checked_sub(FIRST)? as usize;
        KNOWN.lock().unwrap().get(i.checked_sub(HANDLES)?).cloned()
    }

    /// Equal blocks have the same character. `None` once there are too many, which takes thousands of different ones.
    fn char(&self) -> Option<char> {
        let mut known = KNOWN.lock().unwrap();
        let i = match known.iter().position(|b| b == self) {
            Some(i) => i,
            None if known.len() + HANDLES < COUNT => {
                known.push(self.clone());
                known.len() - 1
            }
            None => return None,
        };
        char::from_u32(FIRST + (i + HANDLES) as u32)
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
            Some((before, after)) => format!("[[{before}{{{{{}}}}}{after}]]", self.expr()),
            None => format!("{{{{{}}}}}", self.expr()),
        }
    }

    /// Without hiding by itself, for inside a part that already does.
    fn plain(&self) -> String {
        let (before, after) = self.hide.clone().unwrap_or_default();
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
        match next_variable(section) {
            None => {
                out.push_str("[[");
                out.push_str(section);
                out.push_str("]]");
            }
            Some((start, expr, end)) => {
                let single = next_variable(end).is_none() && !section.contains('\n');
                match Block::new(expr, Some((start, end))).char().filter(|_| single) {
                    Some(c) => out.push(c),
                    None => {
                        out.push(OPEN);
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
        if c == OPEN
            && let Some((inside, next)) = after.split_once(CLOSE)
        {
            let has_block = inside.chars().any(|c| Block::of(c).is_some());
            let plain = |c| match Block::of(c) {
                Some(b) => b.plain(),
                None if c == OPEN => String::new(),
                None => c.to_string(),
            };
            let inside: String = inside.chars().map(plain).collect();
            out += &if has_block { format!("[[{inside}]]") } else { inside };
            rest = next;
            continue;
        }
        match Block::of(c) {
            Some(b) => out += &b.text(),
            None if c == OPEN || c == CLOSE => {}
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
    let open = display[..=at].iter().rposition(|&c| c == OPEN)?;
    let close = open + display[open..].iter().position(|&c| c == CLOSE)?;
    (close >= at).then_some((open, close))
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
        assert_eq!((b.name.as_str(), b.arg.as_deref(), b.hide), ("Time", Some("UTC"), Some(("a".into(), "b".into()))));
        assert!(Block::of('x').is_none() && Block::of(OPEN).is_none());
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
