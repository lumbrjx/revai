//! Text helpers by display width. Pure.
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub fn dw(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// Control characters become spaces.
pub fn clean(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// Cut on the right, ending in "..." when something was cut.
pub fn fit(s: &str, width: usize) -> String {
    if dw(s) <= width {
        return s.to_string();
    }
    if width <= 3 {
        return ".".repeat(width);
    }
    let mut out = String::new();
    let mut used = 0;
    for ch in s.chars() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + cw > width - 3 {
            break;
        }
        out.push(ch);
        used += cw;
    }
    out + "..."
}

/// Cut on the left, starting with "..." when something was cut (for paths).
pub fn fit_left(s: &str, width: usize) -> String {
    if dw(s) <= width {
        return s.to_string();
    }
    if width <= 3 {
        return ".".repeat(width);
    }
    let mut kept: Vec<char> = Vec::new();
    let mut used = 0;
    for ch in s.chars().rev() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + cw > width - 3 {
            break;
        }
        kept.push(ch);
        used += cw;
    }
    kept.reverse();
    format!("...{}", kept.into_iter().collect::<String>())
}

/// Wrap at words by display width. Never empty. A word wider than the width is split.
pub fn wrap(s: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let mut word = word.to_string();
        while dw(&word) > width {
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
            }
            let mut part = String::new();
            let mut used = 0;
            let mut taken = 0;
            for ch in word.chars() {
                let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
                if taken > 0 && used + cw > width {
                    break;
                }
                part.push(ch);
                used += cw;
                taken += 1;
            }
            word = word.chars().skip(taken).collect();
            lines.push(part);
        }
        if word.is_empty() {
            continue;
        }
        if cur.is_empty() {
            cur = word;
        } else if dw(&cur) + 1 + dw(&word) <= width {
            cur.push(' ');
            cur.push_str(&word);
        } else {
            lines.push(std::mem::replace(&mut cur, word));
        }
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Wrap with the first line led by `lead` and the others indented by as much.
pub fn hang(lead: &str, s: &str, width: usize) -> Vec<String> {
    let room = width.saturating_sub(dw(lead)).max(1);
    let pad = " ".repeat(dw(lead));
    wrap(s, room)
        .into_iter()
        .enumerate()
        .map(|(i, l)| format!("{}{l}", if i == 0 { lead } else { &pad }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_turns_control_characters_into_spaces() {
        assert_eq!(clean("a\tb\u{1b}c\nd"), "a b c d");
    }

    #[test]
    fn fit_cuts_on_the_right() {
        assert_eq!(fit("hello world", 8), "hello...");
        assert_eq!(fit("hi", 8), "hi");
        assert_eq!(fit("hello", 2), "..");
        assert_eq!(fit("長長長長", 7), "長長...");
    }

    #[test]
    fn fit_left_cuts_on_the_left() {
        assert_eq!(fit_left("src/storymap/mod.rs", 10), ".../mod.rs");
        assert_eq!(fit_left("a.rs", 10), "a.rs");
    }

    #[test]
    fn wrap_breaks_at_words_and_splits_long_words() {
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("", 5), [""]);
        assert!(wrap("長長長長長", 4).iter().all(|l| dw(l) <= 4));
    }
}
