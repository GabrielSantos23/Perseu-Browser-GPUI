"""Tests for layout.py.

    python3 -m unittest discover -s scripts -p 'test_*.py'
"""

import pathlib
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import layout  # noqa: E402


class Layout(unittest.TestCase):
    def test_only_what_runs_is_copied(self):
        for name in ("libcef.dll", "resources.pak", "icudtl.dat", "v8_context_snapshot.bin", "vk_swiftshader_icd.json"):
            self.assertTrue(layout.is_runtime_file(name), name)
        for name in ("libcef.lib", "CMakeLists.txt", "archive.json", "bootstrap.exe", "CREDITS.html"):
            self.assertFalse(layout.is_runtime_file(name), name)

    def test_cef_is_the_one_the_lock_file_pins(self):
        lock = 'name = "cef-dll-sys"\nversion = "158.1.1+158.0.7"\n'
        with tempfile.TemporaryDirectory() as root:
            root = pathlib.Path(root)
            for version in ("158.0.6", "158.0.7"):
                with self.assertRaises(SystemExit):
                    layout.cef_dir(root, lock)
                folder = root / version / "cef_windows_x86_64"
                folder.mkdir(parents=True)
                (folder / "libcef.dll").touch()
            self.assertEqual(layout.cef_dir(root, lock), folder)

    def test_what_ships_is_followed_through_normal_dependencies(self):
        def node(id, *deps):
            return {"id": id, "deps": [{"pkg": pkg, "dep_kinds": [{"kind": kind}]} for pkg, kind in deps]}
        metadata = {
            "packages": [{"id": i, "name": i, "version": "1"} for i in "abcde"],
            # b is a copy kept in the repository, a member too: it ships all the same.
            "workspace_members": ["b", "a"],
            "resolve": {"nodes": [node("a", ("b", None), ("d", "build")), node("b", ("c", None), ("e", "dev")),
                                  node("c", ("a", None)), node("d"), node("e")]},
        }
        self.assertEqual([p["name"] for p in layout.shipped(metadata, "a")], ["b", "c"])

    def test_a_text_many_crates_share_is_written_once(self):
        text = layout.render("1.0", [("Icons", "ISC")], [("a 1", "MIT", ["MIT text\n"]), ("b 1", "MIT", ["MIT text\n"]), ("c 1", "Zlib", [])])
        self.assertEqual(text.count("MIT text"), 1)
        self.assertIn("For: a 1, b 1\n", text)
        self.assertIn("c 1 (Zlib)", text)


if __name__ == "__main__":
    unittest.main()
