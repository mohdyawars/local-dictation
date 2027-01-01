"""Check local setup without installing a toolchain or touching real hooks."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


MAKEFILE = Path(__file__).resolve().parents[2] / "Makefile"


class MakefileSetupTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.repo = Path(temp.name)
        subprocess.run(["git", "init", "-q"], cwd=self.repo, check=True)
        self.hook = self.repo / ".git/hooks/pre-push"
        stub = self.repo / "rustup"
        stub.write_text("#!/bin/sh\nexit 0\n")
        stub.chmod(0o755)
        self.env = dict(os.environ, PATH=f"{self.repo}{os.pathsep}{os.environ['PATH']}")
        # Ignore user-specific hooksPath settings in the temporary repo.
        subprocess.run(["git", "config", "core.hooksPath", ".git/hooks"], cwd=self.repo, check=True)

    def run_make(self, target):
        subprocess.run(["make", "-f", str(MAKEFILE), target], cwd=self.repo,
                       env=self.env, check=True, capture_output=True, text=True)

    def test_setup_preserves_existing_hook(self):
        self.hook.write_text("#!/bin/sh\necho existing\n")
        self.hook.chmod(0o700)
        self.run_make("setup")
        self.assertEqual(self.hook.read_text(), "#!/bin/sh\necho existing\n")
        self.assertEqual(self.hook.stat().st_mode & 0o777, 0o700)

    def test_setup_does_not_install_hook(self):
        self.run_make("setup")
        self.assertFalse(self.hook.exists())

    def test_explicit_install_preserves_existing_hook(self):
        self.hook.write_text("custom hook\n")
        self.run_make("install-pre-push")
        self.assertEqual(self.hook.read_text(), "custom hook\n")

    def test_explicit_install_creates_executable_hook(self):
        self.run_make("install-pre-push")
        self.assertTrue(os.access(self.hook, os.X_OK))
        self.assertIn("cargo test --locked", self.hook.read_text())
