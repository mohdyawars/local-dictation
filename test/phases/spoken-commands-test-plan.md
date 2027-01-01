# Spoken commands test plan (phase 3b)

Setup first: follow the setup steps in [manual-testing.md](../manual-testing.md#setup). Use invented sentences only.

Turn on **Spoken commands (English)** in the menu and set the language to `en`.

## 18. Commands — passed

Dictate into TextEdit, using "make new line", "make new paragraph", "make bullet point" and "scratch that".

**Pass:** each command does what the README table says. "Please do not scratch that surface" stays unchanged.

## 19. Nothing to insert — passed

Say only "scratch that".

**Pass:** nothing is inserted and the status reads **Nothing to insert**.

## 20. Bullets in a terminal — passed

Open Terminal, type `cat`, press Return, then say "make bullet point apple make bullet point mango".

**Pass:** the text arrives on one line.

## 21. Setting is remembered — passed

With the item checked, run `make restart`.

**Pass:** the item is still checked, and the language and ⌘ key are unchanged.

## 22. Turned off — pending

Turn the item off and say "make new line".

**Pass:** the words are typed as spoken.
