//! Removes line breaks from text headed for a terminal, where one can run a command.
use std::borrow::Cow;

/// Bundle IDs of terminals, and of editors with a built-in terminal. The whole editor is
/// included, because the ID does not show which of its fields has focus.
const TERMINAL_APPS: &[&str] = &[
    "com.apple.Terminal",
    "com.googlecode.iterm2",
    "dev.warp.Warp-Stable",
    "com.mitchellh.ghostty",
    "net.kovidgoyal.kitty",
    "org.alacritty",
    "com.github.wez.wezterm",
    "com.microsoft.VSCode",
    "com.microsoft.VSCodeInsiders",
    "com.vscodium",
    "com.todesktop.230313mzl4w4u92", // Cursor
    "com.exafunction.windsurf",
    "dev.zed.Zed",
    "com.google.android.studio",
];
const JETBRAINS_PREFIX: &str = "com.jetbrains.";

/// An app that cannot be identified counts as a terminal, the safer choice.
fn runs_commands(bundle_id: Option<&str>) -> bool {
    bundle_id.is_none_or(|id| TERMINAL_APPS.contains(&id) || id.starts_with(JETBRAINS_PREFIX))
}

fn is_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// The text to insert into the app. For a terminal, each run of line breaks becomes one
/// space, and breaks at either end are removed.
pub fn for_app<'a>(bundle_id: Option<&str>, text: &'a str) -> Cow<'a, str> {
    if !runs_commands(bundle_id) || !text.contains(is_break) {
        return Cow::Borrowed(text);
    }
    let lines: Vec<_> = text
        .split(is_break)
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    Cow::Owned(lines.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "First part.\nSecond part.\n\nThird part.";
    const FLAT: &str = "First part. Second part. Third part.";

    #[test]
    fn terminals_and_editors_get_one_line() {
        for id in TERMINAL_APPS {
            assert_eq!(for_app(Some(id), TEXT), FLAT, "{id}");
        }
        assert_eq!(for_app(Some("com.jetbrains.pycharm"), TEXT), FLAT);
    }

    #[test]
    fn every_kind_of_break_is_removed() {
        let text = "\none\r\ntwo\rthree \n \n\tfour\u{2028}five\n";
        assert_eq!(
            for_app(Some("com.apple.Terminal"), text),
            "one two three four five"
        );
        assert_eq!(for_app(Some("com.apple.Terminal"), "\n\n"), "");
    }

    #[test]
    fn unidentified_app_counts_as_a_terminal() {
        assert_eq!(for_app(None, TEXT), FLAT);
    }

    #[test]
    fn ordinary_app_keeps_its_breaks() {
        assert_eq!(for_app(Some("com.apple.TextEdit"), TEXT), TEXT);
        assert_eq!(for_app(Some("com.google.Chrome"), TEXT), TEXT);
    }

    #[test]
    fn text_without_breaks_is_unchanged() {
        assert_eq!(for_app(None, " keeps  spacing "), " keeps  spacing ");
    }
}
