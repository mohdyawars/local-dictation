# Safe recordings test plan (phase 1, PR #14)

Setup first: follow Steps 1 to 6 in [manual-testing.md](../manual-testing.md#setup). Use invented sentences only.

## 1. Focus change while recording — passed

1. Open TextEdit with a new document. Have Notes closed or behind it.
2. In Terminal, run this as one line: `sleep 8 && open -a Notes`
3. Straight away, click in the TextEdit document.
4. Hold **Right ⌘** and keep talking, for example by counting aloud.
5. Keep holding until Notes comes to the front, then release.

**Pass:** the mic indicator goes off as soon as Notes appears, nothing is typed into Notes or TextEdit, the menu says
**Use Copy last dictation**, and **Copy last dictation** then ⌘V pastes what you said.

## 2. Return to the field — passed

1. In Terminal, run `sleep 25 && open -a Notes`.
2. Click in TextEdit, hold **Right ⌘** and talk continuously until Notes appears.
3. Click back into the TextEdit document immediately, then release ⌘.

**Pass:** nothing is inserted into TextEdit, and **Copy last dictation** still has your words.

## 3. The 120-second limit — passed

1. Click in an empty TextEdit document.
2. Hold **Right ⌘** and talk for about 2 minutes 15 seconds. Reading an article aloud or counting works. Time it
   with your phone.
3. Do not press other keys or click elsewhere while holding.
4. At 2:00 the mic indicator should go off and the text should appear, while you are still holding ⌘.
5. Release ⌘.

**Pass:** the text is inserted at about 2:00, and releasing does nothing: no second insert, no new recording and no
change of status.

## 4. Another key discards — passed

1. In the app menu, choose **Forget last dictation**.
2. Click in TextEdit.
3. Hold **Right ⌘** and speak for a few seconds.
4. While still holding ⌘, press **C**.
5. Release both keys.

**Pass:** the mic indicator goes off on C, nothing is inserted, the status says **Cancelled — keyboard shortcut** and
**Copy last dictation** is greyed out.

## 5. Microphone lost — passed, with a finding

1. Connect a Bluetooth or USB mic and select it in **System Settings → Sound → Input**.
2. Click in TextEdit.
3. Hold **Right ⌘** and say a clear sentence.
4. Keep holding and disconnect the mic (unplug it, or put the earbuds in their case).
5. Keep holding about 5 more seconds, then release.

**Pass:** the words said before the disconnect are inserted.

**Finding:** they were inserted only after releasing ⌘. The app did not stop by itself, so it probably did not
detect the disconnect.

## 6. Normal use — passed

1. Dictate one short sentence into Notes.
2. Dictate into a text box in a browser.
3. Dictate into Slack's message box (do not send it).

**Pass:** the text appears where the cursor was each time.

Web fields such as Slack need #16. Without it, browser and Electron fields did not work.

## 7. Clipboard — passed

1. Copy the word `banana`.
2. Dictate into Slack or a web page.
3. Press ⌘V.

**Pass:** `banana` is pasted.
