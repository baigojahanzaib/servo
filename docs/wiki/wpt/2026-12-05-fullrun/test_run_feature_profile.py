import contextlib
import io
from pathlib import Path
import shlex
import tempfile
import unittest

from run_feature_profile import CASES, command, main, quote_command


class FeatureProfileTests(unittest.TestCase):
    def test_every_pair_changes_only_flag_and_report_path(self):
        for feature, (pref, _, _) in CASES.items():
            with self.subTest(feature=feature):
                off = command("servo", feature, False, "off.json", "empty", "manifest", "python")
                on = command("servo", feature, True, "on.json", "empty", "manifest", "python")
                differences = [(a, b) for a, b in zip(off, on) if a != b]
                self.assertEqual(differences, [(f"--binary-arg=--pref={pref}=false",
                                                f"--binary-arg=--pref={pref}=true"),
                                               ("off.json", "on.json")])
                self.assertEqual(len(off), len(on))
                self.assertEqual(off[off.index("--metadata") + 1], "empty")
                self.assertEqual(off[off.index("--manifest") + 1], "manifest")
                self.assertIn("--no-manifest-update", off)
                self.assertIn("--no-manifest-download", off)

    def test_full_suites_include_reftests_by_not_restricting_test_type(self):
        for feature in ("anchor-all", "mathml-all", "service-workers-all", "sanitizer-all"):
            cmd = command("servo", feature, True, "out", "empty", "manifest", "python")
            self.assertFalse(any(x.startswith("--test-types") for x in cmd))
            self.assertTrue(cmd[-1].endswith("/"))

    def test_focused_probes_keep_testharness_filter(self):
        cmd = command("servo", "anchor-syntax", True, "out", "empty", "manifest", "python")
        self.assertIn("--test-types=testharness", cmd)
        self.assertEqual(cmd[-2:], list(CASES["anchor-syntax"][2]))

    def test_list_tests_does_not_write_report(self):
        cmd = command("servo", "mathml-all", False, "out", "empty", "manifest", "python", True)
        self.assertIn("--list-tests", cmd)
        self.assertNotIn("--log-wptreport", cmd)

    def test_shell_quoting(self):
        args = ["C:/Program Files/Python/python.exe", "it's a path", "a b"]
        self.assertEqual(shlex.split(quote_command(args, "posix")), args)
        self.assertEqual(quote_command(args, "powershell"),
                         "& 'C:/Program Files/Python/python.exe' 'it''s a path' 'a b'")

    def test_cli_rejects_metadata_override_and_existing_report(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            binary = root / "servo"
            binary.touch()
            manifest = root / "MANIFEST.json"
            manifest.write_text("{}")
            metadata = root / "metadata"
            metadata.mkdir()
            output = root / "results"
            output.mkdir()
            args = ["mathml-all", "--binary", str(binary), "--output-dir", str(output),
                    "--metadata-dir", str(metadata), "--manifest", str(manifest), "--shell", "posix"]
            (metadata / "__dir__.ini").write_text("prefs: [mathml_core_enabled:true]")
            with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                main(args)
            (metadata / "__dir__.ini").unlink()
            (output / "mathml-all-on.json").touch()
            with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                main(args)
            (output / "mathml-all-on.json").unlink()
            with contextlib.redirect_stdout(io.StringIO()) as printed:
                main(args)
            lines = printed.getvalue().splitlines()
            self.assertEqual(len(lines), 2)
            self.assertIn("--binary-arg=--pref=mathml_core_enabled=false", lines[0])
            self.assertIn("--binary-arg=--pref=mathml_core_enabled=true", lines[1])


if __name__ == "__main__":
    unittest.main()
