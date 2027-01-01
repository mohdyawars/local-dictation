//! Browsers, whose text must be pasted. A browser's own fields, such as the address
//! bar, are not web content and can show directly inserted text without using it.

const BROWSER_APPS: &[&str] = &[
    "com.apple.Safari",
    "com.apple.SafariTechnologyPreview",
    "com.brave.Browser",
    "com.google.Chrome",
    "com.microsoft.edgemac",
    "com.operasoftware.Opera",
    "com.vivaldi.Vivaldi",
    "company.thebrowser.Browser",
    "org.chromium.Chromium",
    "org.mozilla.firefox",
    "org.mozilla.firefoxdeveloperedition",
    "org.mozilla.nightly",
];

/// Whether the app is a browser or one of its release channels.
pub fn is_browser(bundle_id: Option<&str>) -> bool {
    bundle_id.is_some_and(|id| {
        BROWSER_APPS.iter().any(|app| {
            id.strip_prefix(app)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_browsers_and_their_channels() {
        for id in [
            "com.google.Chrome",
            "com.google.Chrome.canary",
            "com.apple.Safari",
            "org.mozilla.firefox",
        ] {
            assert!(is_browser(Some(id)), "{id}");
        }
        for id in ["com.apple.Notes", "com.google.ChromeRemoteDesktop"] {
            assert!(!is_browser(Some(id)), "{id}");
        }
        assert!(!is_browser(None));
    }
}
