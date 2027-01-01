# Line-break safety test plan (phase 3a)

Setup first: follow the setup steps in [manual-testing.md](../manual-testing.md#setup). Use invented sentences only.

The engine adds paragraph breaks only after about 300 characters, so speak for at least 40 seconds, with pauses
between sentences. Check in TextEdit first that your speech produces a break.

In a terminal, start with `cat` and press Return, so that anything inserted is only echoed and cannot run. Leave
with Control-D.

## 13. Terminal — passed

1. Open Terminal, type `cat` and press Return.
2. Hold **Right ⌘** and speak for at least 40 seconds, then release.

**Pass:** the text arrives as one line, and `cat` does not echo it, because no line break was sent.

## 14. VS Code terminal — passed

The same as test 13 in the VS Code built-in terminal (Control-`). Web-based editors need #16 to receive text.

## 15. Cursor terminal — not run (Cursor not installed)

The same as test 13 in Cursor, if it is installed.

## 16. Ordinary apps — passed

Dictate the same long passage into TextEdit, Notes, a text box in Safari, one in Chrome and Slack.

**Pass:** paragraph breaks stay. If one arrives as a single line, note which app, because it was not identified.

## 17. Copy keeps breaks — passed

After test 13, choose **Copy last dictation** and paste into TextEdit.

**Pass:** the paragraph breaks are there.
