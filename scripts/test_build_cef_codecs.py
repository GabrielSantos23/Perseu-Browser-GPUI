"""Tests for build-cef-codecs.sh.

    python3 -m unittest discover -s scripts -p 'test_*.py'
"""

import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import unittest


@unittest.skipIf(sys.platform == "win32", "a script for a Mac, which Windows' bash gets no path for")
class CodecPackaging(unittest.TestCase):
    """The part of build-cef-codecs.sh that does not take a day."""

    script = pathlib.Path(__file__).resolve().parent / "build-cef-codecs.sh"

    def package(self, name, out):
        source = pathlib.Path(out) / "source"
        root = source / name
        framework = root / "Release/Chromium Embedded Framework.framework"
        (framework / "Resources").mkdir(parents=True)
        for folder in ("cmake", "include", "libcef_dll"):
            (root / folder).mkdir()
        (root / "CMakeLists.txt").write_text("project(cef)")
        (root / "CREDITS.html").write_text("credits")
        archive = pathlib.Path(out) / f"{name}.tar.bz2"
        subprocess.run(["tar", "-cjf", archive, "-C", source, name], check=True)
        return subprocess.run(
            ["bash", self.script, "--package", archive],
            capture_output=True,
            text=True,
            env={**os.environ, "ORBIT_CEF_OUTPUT": str(pathlib.Path(out) / "cef")},
        )

    def test_the_result_has_the_layout_cef_dll_sys_reads(self):
        version = re.search(r"^CEF_VERSION=(.+)$", self.script.read_text(), re.M).group(1)
        name = f"cef_binary_{version}+gabc+chromium-1_macosarm64_minimal"
        with tempfile.TemporaryDirectory() as out:
            result = self.package(name, out)
            self.assertEqual(result.returncode, 0, result.stderr)
            dest = pathlib.Path(out) / "cef" / version / "cef_macos_aarch64"
            archive = json.loads((dest / "archive.json").read_text())
            self.assertEqual(archive["name"], name)
            self.assertEqual(archive["type"], "minimal")
            for item in ("cmake", "include", "libcef_dll", "CMakeLists.txt"):
                self.assertTrue((dest / item).exists(), item)
            framework = dest / "Chromium Embedded Framework.framework"
            marker = json.loads((framework / "Resources/orbit-cef-build.json").read_text())
            self.assertIs(marker["proprietary_codecs"], True)
            self.assertEqual(marker["cef_version"], version)
            self.assertIn("export CEF_PATH=", result.stdout)

    def test_another_cef_version_is_refused(self):
        name = "cef_binary_1.2.3+gabc+chromium-1_macosarm64_minimal"
        with tempfile.TemporaryDirectory() as out:
            result = self.package(name, out)
        self.assertEqual(result.returncode, 1)
        self.assertIn("is not CEF", result.stderr)


if __name__ == "__main__":
    unittest.main()
