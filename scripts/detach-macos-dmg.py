#!/usr/bin/env python3
"""Detach only the disk image opened by the smoke test, with bounded retries."""
import argparse
import os
import plistlib
import re
import subprocess
import time
from pathlib import Path


def attached_device(attachment: bytes, mountpoint: Path) -> str:
    """Use the whole-disk ID reported by hdiutil attach, not a guessed device."""
    entities = plistlib.loads(attachment)["system-entities"]
    if not any(
        "mount-point" in e
        and Path(e["mount-point"]).resolve() == mountpoint.resolve()
        for e in entities
    ):
        raise ValueError("Attachment does not contain the expected mount point")
    device = entities[0]["dev-entry"]
    if not re.fullmatch(r"/dev/disk[0-9]+", device):
        raise ValueError("Attachment does not identify a whole disk")
    return device


def image_attached(info: bytes, artifact: Path, device: str, mountpoint: Path) -> bool:
    """Match both the original image path and its reported device identifier."""
    for image in plistlib.loads(info)["images"]:
        if Path(image.get("image-path", "")).resolve() != artifact.resolve():
            continue
        entities = image["system-entities"]
        if not any(e.get("dev-entry") == device for e in entities):
            continue
        # A concurrently mounted copy of the same image may reuse a device ID.
        # If a volume is mounted, it must still be our private mount point.
        points = [Path(e["mount-point"]).resolve() for e in entities if "mount-point" in e]
        if not points or mountpoint.resolve() in points:
            return True
    return False


def detach(artifact: Path, mountpoint: Path, attachment: bytes) -> None:
    device = attached_device(attachment, mountpoint)

    def attached() -> bool:
        # Failure to query DiskImages is NOT evidence that the mount is gone.
        info = subprocess.check_output(["hdiutil", "info", "-plist"], timeout=10)
        return image_attached(info, artifact, device, mountpoint)

    # APFS/Disk Arbitration can briefly report busy, then eject asynchronously.
    # Never try to force-detach an ID after the image is no longer registered.
    for attempt in range(5):
        present = attached()
        if not present and not os.path.ismount(mountpoint):
            return
        if present:
            command = ["hdiutil", "detach"]
            if attempt >= 3:
                command.append("-force")
            try:
                subprocess.run([*command, device], check=False, timeout=20)
            except subprocess.TimeoutExpired:
                print("Disk detach timed out; checking attachment state again")
        if not attached() and not os.path.ismount(mountpoint):
            return
        time.sleep(1)
    if attached() or os.path.ismount(mountpoint):
        raise RuntimeError(f"Disk image still attached after retries: {artifact.name}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("artifact", type=Path)
    parser.add_argument("mountpoint", type=Path)
    parser.add_argument("attachment", type=Path)
    args = parser.parse_args()
    detach(args.artifact, args.mountpoint, args.attachment.read_bytes())


if __name__ == "__main__":
    main()
