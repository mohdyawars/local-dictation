"""Deterministic tests of cleanup races; no actual disks are mounted."""
import importlib.util
import plistlib
import subprocess
import unittest
from pathlib import Path
from unittest.mock import patch

spec = importlib.util.spec_from_file_location(
    "detach_dmg", Path(__file__).with_name("detach-macos-dmg.py")
)
dmg = importlib.util.module_from_spec(spec)
spec.loader.exec_module(dmg)

ARTIFACT = Path("/tmp/test-installer.dmg")
MOUNTPOINT = Path("/tmp/test-unique-mount")
DEVICE = "/dev/disk25"
ENTITIES = [
    {"dev-entry": DEVICE},
    {"dev-entry": "/dev/disk30s1", "mount-point": str(MOUNTPOINT)},
]
ATTACHMENT = plistlib.dumps({"system-entities": ENTITIES})


def info(attached: bool, path: Path = ARTIFACT) -> bytes:
    return plistlib.dumps(
        {"images": [{"image-path": str(path), "system-entities": ENTITIES}] if attached else []}
    )


class CleanupTests(unittest.TestCase):
    def test_busy_then_already_ejected(self):
        with (
            patch.object(dmg.subprocess, "check_output", side_effect=[info(True), info(False)]),
            patch.object(dmg.subprocess, "run", return_value=subprocess.CompletedProcess([], 1)) as run,
            patch.object(dmg.os.path, "ismount", return_value=False),
            patch.object(dmg.time, "sleep"),
        ):
            dmg.detach(ARTIFACT, MOUNTPOINT, ATTACHMENT)
            run.assert_called_once_with(["hdiutil", "detach", DEVICE], check=False, timeout=20)

    def test_already_ejected_does_not_touch_another_image(self):
        with (
            patch.object(dmg.subprocess, "check_output", return_value=info(True, Path("/tmp/other.dmg"))),
            patch.object(dmg.subprocess, "run") as run,
            patch.object(dmg.os.path, "ismount", return_value=False),
        ):
            dmg.detach(ARTIFACT, MOUNTPOINT, ATTACHMENT)
            run.assert_not_called()

    def test_busy_then_retry_succeeds(self):
        with (
            patch.object(dmg.subprocess, "check_output", side_effect=[
                info(True), info(True), info(True), info(False)
            ]),
            patch.object(dmg.subprocess, "run") as run,
            patch.object(dmg.os.path, "ismount", return_value=False),
            patch.object(dmg.time, "sleep"),
        ):
            dmg.detach(ARTIFACT, MOUNTPOINT, ATTACHMENT)
            self.assertEqual(run.call_count, 2)
            self.assertTrue(all("-force" not in call.args[0] for call in run.call_args_list))

    def test_reused_device_for_same_image_at_other_mountpoint_is_ignored(self):
        other = plistlib.loads(info(True))
        other["images"][0]["system-entities"][1]["mount-point"] = "/tmp/other-mount"
        with (
            patch.object(dmg.subprocess, "check_output", return_value=plistlib.dumps(other)),
            patch.object(dmg.subprocess, "run") as run,
            patch.object(dmg.os.path, "ismount", return_value=False),
        ):
            dmg.detach(ARTIFACT, MOUNTPOINT, ATTACHMENT)
            run.assert_not_called()

    def test_still_attached_fails_after_normal_and_forced_retries(self):
        with (
            patch.object(dmg.subprocess, "check_output", return_value=info(True)),
            patch.object(dmg.subprocess, "run") as run,
            patch.object(dmg.os.path, "ismount", return_value=True),
            patch.object(dmg.time, "sleep"),
        ):
            with self.assertRaisesRegex(RuntimeError, "still attached"):
                dmg.detach(ARTIFACT, MOUNTPOINT, ATTACHMENT)
            self.assertEqual(run.call_count, 5)
            self.assertEqual(run.call_args_list[0].args[0], ["hdiutil", "detach", DEVICE])
            self.assertEqual(run.call_args_list[-1].args[0], ["hdiutil", "detach", "-force", DEVICE])

    def test_unregistered_but_still_mounted_is_not_success(self):
        with (
            patch.object(dmg.subprocess, "check_output", return_value=info(False)),
            patch.object(dmg.subprocess, "run") as run,
            patch.object(dmg.os.path, "ismount", return_value=True),
            patch.object(dmg.time, "sleep"),
        ):
            with self.assertRaisesRegex(RuntimeError, "still attached"):
                dmg.detach(ARTIFACT, MOUNTPOINT, ATTACHMENT)
            run.assert_not_called()

    def test_info_failure_is_not_success(self):
        with (
            patch.object(dmg.subprocess, "check_output", side_effect=subprocess.CalledProcessError(1, "hdiutil")),
            patch.object(dmg.subprocess, "run") as run,
        ):
            with self.assertRaises(subprocess.CalledProcessError):
                dmg.detach(ARTIFACT, MOUNTPOINT, ATTACHMENT)
            run.assert_not_called()

    def test_attachment_must_match_mountpoint(self):
        with self.assertRaisesRegex(ValueError, "expected mount point"):
            dmg.attached_device(ATTACHMENT, Path("/tmp/another-mount"))


if __name__ == "__main__":
    unittest.main()
