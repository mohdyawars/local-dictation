# Roadmap

**Goal:** speak instead of typing in any app, privately and quickly. Later, speak to get jobs done.

The order matters more than the version numbers. Move to the next stage only when its checkpoint is met.

| Stage | Theme                              | Status               |
| ----- | ---------------------------------- | -------------------- |
| v0.2  | Accurate, fast, safe dictation     | Planned in `docs/v0.2.md` |
| v0.3  | Easy to install and trust          | Next                 |
| v0.4  | Comfortable for daily use          | Next                 |
| v0.5  | "Do a job" with an LLM             | Next                 |
| v0.6  | Better language support            | Later                |
| Later | Linux, Windows, Android, wristband | Not started          |

## v0.2: Accurate, fast, safe dictation

- Personal dictionary and Developer word pack
- Spoken commands
- Models kept in memory between dictations
- Long recordings no longer lost

**Checkpoint:** you use it every day for a week without going back to typing long messages.

## v0.3: Easy to install and trust

| Feature                                | Why                                               | Done when                                            |
| -------------------------------------- | ------------------------------------------------- | ---------------------------------------------------- |
| Signed and notarized Mac app           | macOS may block unsigned downloads                | A new user can open it without a warning             |
| First-run setup                        | Permissions and downloads are easy to get wrong   | A new user dictates a sentence within 3 minutes      |
| Correct paste on every keyboard layout | The paste shortcut uses a fixed key position      | It works on Dvorak                                   |
| Honest "Dictated" status               | Some apps accept text but ignore it               | The app offers Copy when it cannot confirm insertion |
| Less background work                   | The app wakes about 50 times per second when idle | Idle wake-ups are close to zero                      |

Signing needs a paid Apple Developer account. Homebrew can follow once signed releases exist.

**Checkpoint:** 10 people install it without help, and at least 4 still use it after a week.

## v0.4: Comfortable for daily use

| Feature                    | Notes                                                                        |
| -------------------------- | ---------------------------------------------------------------------------- |
| Snippets                   | Say "my email sign-off" to insert saved text. Reuses the text step from v0.2 |
| Tap to start and stop      | For long dictation without holding a key                                     |
| Per-app modes              | For example, no automatic full stop in Terminal                              |
| Live text preview          | Needs a small window. The engine already supports streaming                  |
| More word packs            | Medical and Legal, reviewed by people in those fields                        |
| Import names from Contacts | Optional, and only with permission                                           |

Build snippets and tap to start first. Let user feedback decide the rest.

**Checkpoint:** users ask for new uses more often than they report basic problems.

## v0.5: "Do a job" with an LLM

A **second shortcut** starts a job, so normal dictation stays fast and the app never has to guess.

1. **Voice to coding prompt:** turns rough speech into a clear prompt.
2. **Edit selected text:** "make this shorter" or "make this polite".
3. **Project words:** collect file and function names from a folder the user picks.
4. **Actions:** reminders, notes and terminal commands.
5. **Extensions:** only after two or three built-in actions work well.

**Rules**

- The LLM is optional and off by default.
- Offer a local model. Clearly label anything sent to the cloud.
- Reading and drafting can run straight away. Sending, deleting and running commands always ask first.
- Repeat names, numbers and times back before acting on them.

**Checkpoint:** at least 25 of 30 test commands give the right result.

## v0.6: Better language support

| Feature                      | Notes                                                                       |
| ---------------------------- | --------------------------------------------------------------------------- |
| Hinglish test                | 30 everyday commands in Hindi, English and Hinglish, half recorded outdoors |
| Automatic language detection | Needs one more small model. Picks one language per recording                |
| Spoken commands in Hindi     | Then other languages people use                                             |
| Clearer language menu        | Language names and recent choices instead of 94 codes                       |

Run the **Hinglish test early**, even during v0.2, because the mobile idea depends on it.

TinyASR covers 12 of India's 22 scheduled languages, plus English. Do not advertise "all Indian languages".

## Later: more platforms

### Linux

1. **Command-line version and release pipeline.** Transcription already builds on Linux. Add a Linux CI job, a `.deb`
   and an AppImage. The publish step must change too, because it expects exactly 2 Mac installers.
2. **Desktop app.** Needs new code for the shortcut and for typing into other apps. Start with Ubuntu's GNOME desktop,
   and copy the text when typing is not possible.

### Windows

Consider this before the full Linux desktop app if the goal is to reach more everyday users in India.

### Android

Start with three jobs: reminders, messages and navigation. Launch from earbuds or the phone's assistant gesture.
**Start only if** the Hinglish test passes and people use the v0.5 job shortcut regularly.

### Wristband

1. Test raise-to-talk on an existing smartwatch.
2. Build a rough prototype with a development board.
3. Take pre-orders.
4. Pay for custom hardware only after that.

**Start only if** people use the Android app every day.

## Not planned

- Always-on listening
- Saving audio or transcripts by default
- Accounts or tracking
- Training a custom speech model