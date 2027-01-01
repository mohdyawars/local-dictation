# Manual testing

Checks that need a real Mac, how they were run and what the results were. Tick a box by changing `[ ]` to `[x]`.

Last run: 2026-12-31 and 2027-01-01 on a MacBook Air M1, macOS 26.5.2, using one build containing #14, #15 and #16.

Use invented sentences only. Do not paste transcripts of real speech into this file.

## Setup

Run these from the repository folder. `make` lists all the commands. `make install` builds whatever branch is
checked out, so switch to the branch you want to test first. To install an app already built in `dist/` without
rebuilding it, use `make reset-permissions install-built run`.

Step-by-step instructions for each test: [safe recordings](phases/safe-recordings-test-plan.md), [faster dictation](phases/faster-dictation-test-plan.md), [line-break safety](phases/line-break-safety-test-plan.md), [spoken commands](phases/spoken-commands-test-plan.md).

- [x] **Step 1.** `make reset-permissions install run` (clear old permissions, build, install, open with timing)
- [x] **Step 2.** Enable Input Monitoring: in the app menu, **Permissions → Request Input Monitoring**, then switch
  Local Dictation on. Or go to System Settings → Privacy & Security → Input Monitoring (`make settings`).
- [x] **Step 3.** Enable Accessibility: **System Settings → Privacy & Security → Accessibility**, switch Local
  Dictation on. If it is not listed, click **+** and add it from Applications.
- [x] **Step 4.** `make restart` so the permissions apply
- [x] **Step 5.** `make log` in another terminal, and leave it running
- [x] **Step 6.** Click in TextEdit, hold Right ⌘, speak and release. Allow the microphone if asked. The text
  appears and the menu status reads **Dictated**.

When you finish testing: `make quit`

## Commands

| Task | Command | It runs |
| --- | --- | --- |
| Build | `make build` | `./scripts/package-macos.sh` |
| Install (builds and quits first) | `make install` | `rm -rf "/Applications/Local Dictation.app"`, then `ditto "dist/Local Dictation.app" "/Applications/Local Dictation.app"` |
| Install what is already in `dist/` (no build) | `make install-built` | quits the app, then the same `rm -rf` and `ditto` |
| Open with timing | `make run` | `open -n --env LOCAL_DICTATION_TIMING=1 --stderr "$PWD/dist/timing.log" "/Applications/Local Dictation.app"` |
| Quit | `make quit` | `pkill -f` on the app |
| Quit and reopen | `make restart` | `make quit`, then `make run` |
| Watch timings | `make log` | `tail -f dist/timing.log` |
| CPU and memory use | `make status` | `ps` for the running app |
| Reset permissions (quits first) | `make reset-permissions` | `tccutil reset` for `ListenEvent`, `Accessibility` and `Microphone` |
| Input Monitoring settings | `make settings` | `open` on that System Settings page |
| Setup toolchain | `make setup` | installs and pins the CI Rust toolchain, without changing Git hooks |
| Optional pre-push hook | `make install-pre-push` | installs the checks hook only if no existing hook is present |
| Checks | `make check` | format check, clippy and all tests |

## Phase 1: safe recordings (PR #14)

- [x] **1. Focus change.** Run `sleep 8 && open -a Notes`, switch to TextEdit, hold Right ⌘ and keep talking until
  Notes opens. Pass: mic indicator goes off, nothing typed in Notes, **Copy last dictation** pastes your words.
- [x] **2. Return to the field.** Repeat with a long sentence and click back into TextEdit as soon as Notes opens.
  Pass: nothing is inserted.
- [x] **3. Limit.** Hold Right ⌘ and talk for over 2 minutes. Pass: at 2:00 the text is inserted, and releasing
  does nothing.
- [x] **4. Another key.** Click **Forget last dictation**, hold Right ⌘, speak, then press C while still holding.
  Pass: nothing is inserted and **Copy last dictation** stays greyed out.
- [x] **5. Microphone lost.** With a Bluetooth or USB mic, disconnect it mid-sentence. Pass: the words before the
  disconnect appear.
- [x] **6. Normal use.** Dictate into Notes.
- [x] **6b.** Dictate into a browser.
- [x] **6c.** Dictate into Slack.
- [x] **7. Clipboard.** Copy the word `banana`, dictate into Slack, then press ⌘V. Pass: `banana` pastes.

## Phase 2: faster dictation (PR #15)

- [x] **8. Warm model.** Dictate twice within a minute. Pass: the second adds a `recognition` line and no
  `model load`.
- [x] **9. Idle unload (retest).** Note memory in Activity Monitor, use normal Command shortcuts but do not dictate for 6 minutes.
  Pass: memory drops, and the next dictation logs `model load` again.
- [x] **10. Pack switch (retest).** Pick a language on another pack, wait for the download, switch back to `en` and dictate.
  Pass: `model load` appears again.
- [x] **11. Cancelled Command shortcut.** Cold cache, ordinary Command shortcut. Pass: no `model load` until dictation starts.
- [x] **12. Switch or reinstall during preload.** Cancel a cold recording and change packs or reinstall. Pass: next dictation loads the selected verified model.

Web fields were retested on 2027-01-01 with the rebased #16 and passed: WhatsApp Web, Slack in the browser and Claude
desktop.

## Phase 3a: line-break safety

Tested on 2027-01-01 on the same Mac, with a build that had this change and #16.

- [x] **13. Terminal.** Dictate more than 300 characters into Terminal. Pass: one line, nothing runs.
- [x] **14. VS Code terminal.** The same in the VS Code built-in terminal.
- [ ] **15. Cursor terminal.** The same in the Cursor built-in terminal, if Cursor is installed.
  Not run: Cursor is not installed. It is on the terminal list, so it will probably work, but this is untested.
- [x] **16. Ordinary apps.** Dictate more than 300 characters into TextEdit, Notes, Safari, Chrome and Slack.
  Pass: paragraph breaks stay.
- [x] **17. Copy keeps breaks.** After test 13, **Copy last dictation** and paste into TextEdit. Pass: breaks are there.

## Phase 3b: spoken commands

Tested on 2027-01-01 on the same Mac, with a build that had this change and #20, but not #16.

- [x] **18. Commands.** Line break, paragraph, bullet and "scratch that" work; "do not scratch that surface" is unchanged.
- [x] **19. Nothing to insert.** Only "scratch that": nothing is inserted.
- [x] **20. Bullets in a terminal.** The text arrives on one line.
- [x] **21. Setting is remembered** after a restart, with the language and Command key.
- [x] **22. Turned off.** With the item off, "make new line" is typed as spoken.

## Known issues (also on upstream `main`)

- The app uses close to a full CPU core while running. Check with `make status`, and `make quit` when you finish.
- The status text does not refresh after you grant a permission.

## Results

- Test 5: the words said before the disconnect were inserted, but only after releasing ⌘. The app did not stop by
  itself, so it probably did not detect the disconnect.
- Tests 6c and 7: web-based fields such as Slack need #16. Without it they never start listening, or the text is
  not inserted.
- Test 9: measured with `footprint`, 12 MB after about 12 idle minutes and 65 MB after reloading.
