# Faster dictation test plan (phase 2, PR #15)

Setup first: follow Steps 1 to 6 in [manual-testing.md](../manual-testing.md#setup). Use invented sentences only.

Keep `make log` running for all of these. The log holds durations only.

## 8. Warm model — passed

1. Click in TextEdit and dictate a short sentence.
2. Within a minute, dictate another.

**Pass:** the first may add `model load` and `recognition` lines. The second adds only a `recognition` line.

## 9. Idle unload — passed (retested after preload fix)

1. Dictate once.
2. Open **Activity Monitor → Memory**, search `local-dictation` and note the figure.
3. Use normal Command shortcuts (such as ⌘C and ⌘V) for 6 minutes, but do not dictate.
   They should not start a model load or restart the idle timer.
4. Check the figure again.
5. Dictate once more.

**Pass:** the memory figure is clearly lower after waiting, and the last dictation adds a new `model load` line.

Measured with `footprint`: 12 MB after about 12 idle minutes, 65 MB after the next dictation reloaded the models.

## 10. Pack switch — passed (retested after preload fix)

1. In the app menu, under **Language**, choose `hi` (Hindi). It downloads about 30 MB.
2. When the status says **Ready**, switch back to `en`.
3. Click in TextEdit and dictate.

**Pass:** the log adds a new `model load` line.

## 11. Cancelled Command shortcut — pending

1. Let the cache unload (or restart the app), then focus a text field.
2. Use a normal shortcut with the configured Command key, without holding it for dictation.
3. Check the timing log: there should be no `model load` line from the shortcut.
4. Hold Command long enough to start recording, speak, and release.

**Pass:** the normal shortcut did not load the models; the actual dictation did.

## 12. Switch or reinstall during preload — pending

1. Start a recording with a cold model, then cancel it.
2. Immediately select a different language pack or choose to reinstall the pack.
3. After setup finishes, dictate in the selected language.

**Pass:** the old preload does not replace the model for the selected pack. A fresh, verified load happens as needed.
