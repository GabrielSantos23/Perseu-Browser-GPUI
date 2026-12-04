"""Tests for changelog.py.

    python3 -m unittest discover -s scripts -p 'test_*.py'
"""

import datetime
import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).parent))

import changelog  # noqa: E402


class PreviousTag(unittest.TestCase):
    def test_the_newest_older_version_by_number(self):
        tags = ["v0.1.2", "v0.1.10", "v0.1.9", "v0.2.0", "nightly"]
        self.assertEqual(changelog.previous_tag(tags, "0.1.11"), "v0.1.10")
        self.assertEqual(changelog.previous_tag(tags, "0.1.10"), "v0.1.9")

    def test_none_before_the_first(self):
        self.assertIsNone(changelog.previous_tag(["v0.1.2"], "0.1.1"))


class Draft(unittest.TestCase):
    def test_lists_the_commits_in_a_comment_that_stays_closed(self):
        text = changelog.draft("0.1.11", "v0.1.10", ["Fix it", "Pass --arg through"])
        self.assertIn('version: "0.1.11"', text)
        self.assertIn("Commits since v0.1.10", text)
        comment = text[text.index("<!--") + 4 : text.index("-->")]
        self.assertNotIn("--", comment)
        self.assertIn("- Fix it", comment)


class SetDate(unittest.TestCase):
    def test_adds_the_date_then_replaces_it(self):
        text = changelog.draft("0.1.11", None, [])
        dated = changelog.set_date(text, datetime.date(2026, 12, 4))
        self.assertIn("date: 2026-12-04\n---\n", dated)
        again = changelog.set_date(dated, datetime.date(2026, 12, 5))
        self.assertIn("date: 2026-12-05\n---\n", again)
        self.assertNotIn("2026-12-04", again)
        self.assertNotIn("<!--", dated)
        self.assertTrue(again.endswith("- **What went wrong.** That it no longer does.\n"))


if __name__ == "__main__":
    unittest.main()
