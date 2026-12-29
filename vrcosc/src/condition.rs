//! When a part of a message hides: `[[hide if CPU above "80": text]]` in the saved text.

use crate::template;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Test {
    Above,
    Below,
    Is,
    IsNot,
    Contains,
    Lacks,
    Empty,
    Filled,
}

impl Test {
    pub const ALL: [Test; 8] =
        [Test::Above, Test::Below, Test::Is, Test::IsNot, Test::Contains, Test::Lacks, Test::Empty, Test::Filled];

    /// As it's saved.
    fn word(self) -> &'static str {
        match self {
            Test::Above => "above",
            Test::Below => "below",
            Test::Is => "is",
            Test::IsNot => "is not",
            Test::Contains => "contains",
            Test::Lacks => "lacks",
            Test::Empty => "is empty",
            Test::Filled => "is filled",
        }
    }

    /// As it's shown for a variable.
    pub fn label(self, expr: &str) -> &'static str {
        let when = matches!(name(expr), "Time" | "Time12" | "Date" | "Sunrise" | "Sunset");
        match self {
            Test::Above if when => "is after",
            Test::Above => "is above",
            Test::Below if when => "is before",
            Test::Below => "is below",
            Test::Is => "is",
            Test::IsNot => "is not",
            Test::Contains => "contains",
            Test::Lacks => "doesn't contain",
            Test::Empty => "has nothing to show",
            Test::Filled => "has something to show",
        }
    }

    pub fn compares(self) -> bool {
        !matches!(self, Test::Empty | Test::Filled)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    /// The variable to look at, like `CPU` or `Time|Asia/Tokyo`.
    pub expr: String,
    pub test: Test,
    pub value: String,
}

fn name(expr: &str) -> &str {
    expr.split('|').next().unwrap_or(expr).trim()
}

impl Condition {
    pub fn new(expr: impl Into<String>, test: Test) -> Self {
        Self { expr: expr.into(), test, value: String::new() }
    }

    /// Split what's in a `[[section]]` into its condition, if it has one, and the text.
    pub fn split(section: &str) -> (Option<Self>, &str) {
        Self::parse(section).map_or((None, section), |(condition, text)| (Some(condition), text))
    }

    fn parse(section: &str) -> Option<(Self, &str)> {
        let rest = section.strip_prefix("hide if ")?;
        let found = Test::ALL.into_iter().filter_map(|test| {
            let mark = if test.compares() { format!(" {} \"", test.word()) } else { format!(" {}:", test.word()) };
            rest.find(&mark).map(|at| (at, test, at + mark.len()))
        });
        let (at, test, end) = found.min_by_key(|f| f.0)?;
        let expr = &rest[..at];
        if expr.trim().is_empty() || expr.contains(['"', ':', '{', '}', '\n']) {
            return None;
        }
        let (value, text) = if test.compares() { rest[end..].split_once("\":")? } else { ("", &rest[end..]) };
        if value.contains(['"', '\n', '{', '}']) {
            return None;
        }
        Some((Self { expr: expr.trim().into(), test, value: value.into() }, text.strip_prefix(' ').unwrap_or(text)))
    }

    /// The start of a section, up to its text.
    pub fn text(&self) -> String {
        let word = self.test.word();
        if self.test.compares() { format!("hide if {} {word} \"{}\": ", self.expr, self.value) } else { format!("hide if {} {word}: ", self.expr) }
    }

    /// Whether there's still something to fill in. It's never met then.
    pub fn unfinished(&self) -> bool {
        self.test.compares() && self.value.trim().is_empty()
    }

    /// Remove what can't be in a value.
    pub fn clean(&mut self) {
        self.value.retain(|c| !"\"{}[]\n".contains(c));
    }

    /// Whether to hide right now. Comparing with something that has no data is never true.
    pub fn met(&self) -> bool {
        self.holds(self.now().as_deref())
    }

    /// What it looks at right now.
    pub fn now(&self) -> Option<String> {
        if self.test.compares() { template::compared_value(&self.expr) } else { template::value(&self.expr) }
    }

    fn holds(&self, now: Option<&str>) -> bool {
        match (self.test, now) {
            (Test::Empty, now) => return now.is_none(),
            (Test::Filled, now) => return now.is_some(),
            _ if self.unfinished() => return false,
            _ => {}
        }
        let Some(now) = now else { return false };
        let (now, value) = (now.trim().to_lowercase(), self.value.trim().to_lowercase());
        let same = || now == value || exact(&now).is_some_and(|n| Some(n) == exact(&value));
        let compare = || amount(&now).zip(amount(&value));
        match self.test {
            Test::Is => same(),
            Test::IsNot => !same(),
            Test::Contains => now.contains(&value),
            Test::Lacks => !now.contains(&value),
            Test::Above => compare().is_some_and(|(a, b)| a > b),
            Test::Below => compare().is_some_and(|(a, b)| a < b),
            Test::Empty | Test::Filled => false,
        }
    }

    /// For example "CPU is above 80".
    pub fn describe(&self) -> String {
        let label = template::find(name(&self.expr)).map_or(name(&self.expr), |v| v.short());
        let test = self.test.label(&self.expr);
        if self.test.compares() { format!("{label} {test} {}", self.value.trim()) } else { format!("{label} {test}") }
    }
}

/// A number, time, date or duration, if that's all there is.
fn exact(text: &str) -> Option<f64> {
    if let Ok(n) = text.parse::<f64>() {
        return n.is_finite().then_some(n);
    }
    if let Ok(date) = text.parse::<chrono::NaiveDate>() {
        return Some(date.signed_duration_since(chrono::NaiveDate::default()).num_days() as f64);
    }
    // 14:05, 2:05 pm or 1:02:03
    let (clock, half) = match (text.strip_suffix("am"), text.strip_suffix("pm")) {
        (Some(t), _) => (t.trim(), Some(0.0)),
        (_, Some(t)) => (t.trim(), Some(12.0)),
        _ => (text, None),
    };
    if clock.contains(':') || half.is_some() {
        let mut parts = clock.split(':').map(|p| p.parse::<u32>().ok().map(f64::from));
        let mut first = parts.next()??;
        if let Some(half) = half {
            first = first % 12.0 + half;
        }
        let more: Option<Vec<f64>> = parts.collect();
        // Just an hour, like "10 pm", counts in minutes too.
        let more = more.map(|m| if m.is_empty() { vec![0.0] } else { m })?;
        return Some(more.into_iter().fold(first, |sum, part| sum * 60.0 + part));
    }
    // 3d 4h, 2h 5m
    let mut minutes = 0.0;
    for part in text.split_whitespace() {
        let unit = [('d', 1440.0), ('h', 60.0), ('m', 1.0)].into_iter().find_map(|(c, size)| Some((part.strip_suffix(c)?, size)));
        let (count, size) = unit?;
        minutes += count.parse::<u32>().ok().map(f64::from)? * size;
    }
    (!text.trim().is_empty()).then_some(minutes)
}

/// Like [`exact`], or the number a text starts with: "7°C", "6 km/h".
fn amount(text: &str) -> Option<f64> {
    exact(text).or_else(|| {
        let end = text.char_indices().find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || (i == 0 && c == '-'))).map_or(text.len(), |(i, _)| i);
        text[..end].parse().ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holds(now: &str, test: Test, value: &str) -> bool {
        Condition { expr: "CPU".into(), test, value: value.into() }.holds((!now.is_empty()).then_some(now))
    }

    #[test]
    fn saves_and_reads() {
        for test in Test::ALL {
            let value = if test.compares() { "a: b is \u{2764}" } else { "" };
            let c = Condition { expr: "Time|Asia/Tokyo".into(), test, value: value.into() };
            let section = format!("{}x is empty: \"y\": z", c.text());
            assert_eq!(Condition::split(&section), (Some(c), "x is empty: \"y\": z"));
        }
        // Spaces at the start of the text belong to it.
        assert_eq!(Condition::split("hide if CPU is empty:   x").1, "  x");
        for text in ["hide if", "hide if you like: x", "hide if {{CPU}} above \"8\": x", "hide if CPU above \"8", "hide if  above \"8\": x", "x"] {
            assert_eq!(Condition::split(text), (None, text));
        }
    }

    #[test]
    fn compares_numbers_times_and_text() {
        use Test::*;
        assert!(holds("100", Above, "80") && !holds("80", Above, "80") && holds("9", Below, "80"));
        assert!(holds("-3°C", Below, "0") && holds("6 km/h", Above, "5.5"));
        assert!(holds("22:30", Above, "22:00") && holds("7:05", Below, "10:00") && holds("07:05", Is, "7:05"));
        assert!(holds("2:05 PM", Above, "13:00") && holds("12:10 AM", Below, "1:00 am") && holds("11:00 PM", Above, "10 pm"));
        assert!(holds("3h 12m", Above, "45m") && holds("1d 2h", Above, "5h"));
        assert!(holds("2026-12-28", Above, "2026-11-30"));
        assert!(holds("Monday", Is, "monday ") && holds("Monday", IsNot, "Friday"));
        assert!(holds("Rick Astley", Contains, "rick") && holds("Rick Astley", Lacks, "x"));
        // Not the same just because both start with it.
        assert!(!holds("99 Red Balloons", Is, "99 Problems"));
        assert!(!holds("abc", Above, "1") && !holds("5", Above, "abc"));
    }

    #[test]
    fn without_data_or_value() {
        for test in Test::ALL {
            assert_eq!(holds("", test, "5"), test == Test::Empty);
            assert_eq!(holds("5", test, " "), test == Test::Filled);
        }
    }
}
