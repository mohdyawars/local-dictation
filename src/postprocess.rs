//! Spoken commands: simple English rules applied to the engine's text.
//!
//! The "make ..." phrases count wherever they appear, because the engine often puts no punctuation around them.
//! "scratch that" deletes text, so it counts only when punctuation sets it apart.

#[derive(Clone, Copy)]
enum Command {
    Break(&'static str),
    Bullet,
    Scratch,
}

const PHRASES: [(&[&str], Command); 4] = [
    (&["make", "new", "line"], Command::Break("\n")),
    (&["make", "new", "paragraph"], Command::Break("\n\n")),
    (&["make", "bullet", "point"], Command::Bullet),
    (&["scratch", "that"], Command::Scratch),
];

fn is_punctuation(c: char) -> bool {
    matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '…' | '।')
}

/// Splits text into words, each with the whitespace before it.
fn words(mut text: &str) -> Vec<(&str, &str)> {
    let mut words = Vec::new();
    while let Some(start) = text.find(|c: char| !c.is_whitespace()) {
        let (space, rest) = text.split_at(start);
        let (word, rest) = rest.split_at(rest.find(char::is_whitespace).unwrap_or(rest.len()));
        words.push((space, word));
        text = rest;
    }
    words
}

/// The command starting at `words[0]` and its length in words. Only its last word may carry punctuation.
fn command(words: &[(&str, &str)]) -> Option<(Command, usize)> {
    PHRASES.iter().find_map(|(phrase, command)| {
        let found = words.get(..phrase.len())?;
        let matches = phrase
            .iter()
            .zip(found)
            .enumerate()
            .all(|(i, (want, (_, word)))| {
                let word = if i + 1 == phrase.len() {
                    word.trim_end_matches(is_punctuation)
                } else {
                    word
                };
                word.eq_ignore_ascii_case(want)
            });
        matches.then_some((*command, phrase.len()))
    })
}

/// Whether the words from `start` to `end` have punctuation, a line break or an end of the text on both sides.
fn stands_alone(words: &[(&str, &str)], start: usize, end: usize) -> bool {
    let before =
        start == 0 || words[start - 1].1.ends_with(is_punctuation) || words[start].0.contains('\n');
    let after = end == words.len()
        || words[end - 1].1.ends_with(is_punctuation)
        || words[end].0.contains('\n');
    before && after
}

/// Deletes the last sentence of `out`. A line break or bullet before it is handed back in `pending`.
fn scratch(out: &mut String, pending: &mut String) {
    pending.clear();
    let end = out
        .trim_end_matches(|c: char| c.is_whitespace() || is_punctuation(c))
        .len();
    out.truncate(end);
    let mut start = 0;
    let mut chars = out.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let sentence_end = matches!(c, '.' | '?' | '!' | '।')
            && chars.peek().is_some_and(|(_, next)| next.is_whitespace());
        if c == '\n' || sentence_end {
            start = i + c.len_utf8();
        }
    }
    let kept = out[..start].trim_end().len();
    if out[kept..start].contains('\n') {
        pending.push_str(&out[kept..start]);
    }
    if out[start..].trim_start().starts_with("- ") {
        pending.push_str("- ");
    }
    out.truncate(kept);
}

fn push_capitalised(out: &mut String, word: &str) {
    match word.char_indices().find(|(_, c)| c.is_alphabetic()) {
        Some((i, c)) => {
            out.push_str(&word[..i]);
            out.extend(c.to_uppercase());
            out.push_str(&word[i + c.len_utf8()..]);
        }
        None => out.push_str(word),
    }
}

/// Applies the spoken commands. The result is empty if they leave nothing to insert.
pub fn apply(text: &str) -> String {
    let words = words(text);
    let mut out = String::new();
    // A break or bullet waiting for the next word.
    let mut pending = String::new();
    // Set after "scratch that", whose handed-back break is dropped if nothing follows.
    let mut scratched = false;
    let mut i = 0;
    while i < words.len() {
        let found = command(&words[i..]).filter(|&(command, length)| {
            !matches!(command, Command::Scratch)
                || !pending.is_empty()
                || stands_alone(&words, i, i + length)
        });
        if let Some((command, length)) = found {
            if matches!(command, Command::Scratch) {
                scratch(&mut out, &mut pending);
                scratched = true;
            } else {
                let end = out
                    .trim_end_matches(|c: char| c.is_whitespace() || c == ',')
                    .len();
                out.truncate(end);
                if let Command::Break(text) = command {
                    pending.push_str(text);
                } else {
                    let at_line_start =
                        pending.ends_with('\n') || (out.is_empty() && pending.is_empty());
                    pending.push_str(if at_line_start { "- " } else { "\n- " });
                }
                scratched = false;
            }
            i += length;
            continue;
        }
        let (space, word) = words[i];
        let starts_sentence = scratched
            && (!pending.is_empty() || out.is_empty() || out.ends_with(['.', '?', '!', '।']));
        if !pending.is_empty() {
            out.push_str(&pending);
            pending.clear();
        } else if !out.is_empty() {
            out.push_str(space);
        }
        if starts_sentence {
            push_capitalised(&mut out, word);
        } else {
            out.push_str(word);
        }
        scratched = false;
        i += 1;
    }
    if !scratched {
        out.push_str(&pending);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(cases: &[(&str, &str)]) {
        for (input, output) in cases {
            assert_eq!(apply(input), *output, "input: {input}");
        }
    }

    #[test]
    fn breaks_and_bullets_need_no_punctuation() {
        check(&[
            (
                "Buy some milk make new line call the plumber.",
                "Buy some milk\ncall the plumber.",
            ),
            (
                "Buy some milk, make new line, call the plumber.",
                "Buy some milk\ncall the plumber.",
            ),
            (
                "Thanks. Make new paragraph. I will reply.",
                "Thanks.\n\nI will reply.",
            ),
            (
                "Make bullet point apple, make bullet point mango.",
                "- apple\n- mango.",
            ),
            (
                "Here is the list: make bullet point pens",
                "Here is the list:\n- pens",
            ),
            (
                "Title make new line make bullet point pens",
                "Title\n- pens",
            ),
            ("MAKE NEW LINE hello make new line", "\nhello\n"),
        ]);
    }

    #[test]
    fn scratch_that_deletes_the_last_sentence() {
        check(&[
            ("Meet at five. Scratch that. Meet at six.", "Meet at six."),
            (
                "Hello. Meet at five. Scratch that. Meet at six.",
                "Hello. Meet at six.",
            ),
            ("Meet at five, scratch that, meet at six.", "Meet at six."),
            ("One. Two. Scratch that. Scratch that. Three.", "Three."),
            ("Meet at 5.30. Scratch that.", ""),
            ("Scratch that.", ""),
            ("नमस्ते। चलो। scratch that.", "नमस्ते।"),
        ]);
    }

    #[test]
    fn scratch_that_keeps_earlier_lines_and_bullets() {
        check(&[
            (
                "Hello make new line wrong, scratch that, right",
                "Hello\nRight",
            ),
            (
                "Make bullet point apple, make bullet point pear, scratch that, plum",
                "- apple\n- Plum",
            ),
            ("Make bullet point apple, scratch that.", ""),
            ("Done. Make new line, scratch that.", ""),
        ]);
    }

    #[test]
    fn ordinary_speech_is_unchanged() {
        for text in [
            "Don't scratch that surface.",
            "Please do not scratch that.",
            "Add a new line of code.",
            "First item, new line, second item.",
            "We should make bullet points for the talk.",
            "We make new lines of shoes.",
            "Make, new line.",
            "Sorry for the delay.",
            "Fine 👍 and done.\n\nNext paragraph.",
            "",
        ] {
            assert_eq!(apply(text), text);
        }
    }

    #[test]
    fn handles_very_long_text() {
        let text = "word ".repeat(50_000) + "make new line end";
        assert!(apply(&text).ends_with("word\nend"));
    }
}
