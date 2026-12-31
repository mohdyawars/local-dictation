# Faster dictation test plan (phase 2, PR #15)

Setup first: follow Steps 1 to 6 in [manual-testing.md](manual-testing.md#setup). Use invented sentences only.

Keep `make log` running for all of these. The log holds durations only.

## 8. Warm model — passed

1. Click in TextEdit and dictate a short sentence.
2. Within a minute, dictate another.

**Pass:** the first may add `model load` and `recognition` lines. The second adds only a `recognition` line.

## 9. Idle unload — passed

1. Dictate once.
2. Open **Activity Monitor → Memory**, search `local-dictation` and note the figure.
3. Do not press Right ⌘ for 6 minutes, including in shortcuts, because that restarts the timer.
4. Check the figure again.
5. Dictate once more.

**Pass:** the memory figure is clearly lower after waiting, and the last dictation adds a new `model load` line.

Measured with `footprint`: 12 MB after about 12 idle minutes, 65 MB after the next dictation reloaded the models.

## 10. Pack switch — passed

1. In the app menu, under **Language**, choose `hi` (Hindi). It downloads about 30 MB.
2. When the status says **Ready**, switch back to `en`.
3. Click in TextEdit and dictate.

**Pass:** the log adds a new `model load` line.
