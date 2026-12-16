"""Verify the macOS packaging gate without requiring a macOS host."""
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "desktop/scripts"))
import verify_distribution


class MacDistributionTests(unittest.TestCase):
    def exercise(self, fail_at=None):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            dmg = root / "apps/desktop/src-tauri/target/release/bundle/dmg/Portia.dmg"
            dmg.parent.mkdir(parents=True)
            dmg.touch()
            commands = []

            def run(args, *, check):
                self.assertTrue(check)
                commands.append(args)
                if args[0] == fail_at:
                    raise RuntimeError(fail_at)

            with patch.object(verify_distribution, "ROOT", root), patch.object(
                sys, "argv", ["verify_distribution", "--target", "aarch64-apple-darwin"]
            ), patch.object(verify_distribution.subprocess, "run", side_effect=run), patch.object(
                verify_distribution, "verify"
            ) as verify:
                if fail_at:
                    with self.assertRaisesRegex(RuntimeError, fail_at):
                        verify_distribution.main()
                    verify.assert_not_called()
                else:
                    verify_distribution.main()
                    self.assertEqual(verify.call_args.args[0].parents[2], commands[2][2])
            return commands

    def test_verifies_copy_from_final_disk_image(self):
        commands = self.exercise()
        self.assertEqual([cmd[0] for cmd in commands], ["hdiutil", "hdiutil", "ditto", "hdiutil", "codesign"])
        self.assertEqual(commands[2][2], commands[-1][-1])

    def test_copy_failure_detaches_disk(self):
        self.assertEqual(self.exercise("ditto")[-1][:2], ["hdiutil", "detach"])

    def test_invalid_signature_blocks_runtime_checks(self):
        self.exercise("codesign")
