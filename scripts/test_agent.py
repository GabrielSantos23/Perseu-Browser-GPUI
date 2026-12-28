import unittest

import agent


class Log(unittest.TestCase):
    def test_keeps_what_happened_and_drops_the_frames(self):
        text = "\n".join([
            "PRESENT 1.0 render forced=false rects=1",
            "PRESENT 1.1 pointer Left Pressed at (1.0, 2.0) dragging=false",
            "PRESENT 1.2 popup draw NodeId(3)",
            "PRESENT 1.3 popup show NodeId(3) at 1",
            "PRESENT 1.4 action downloads_open",
            "warning: app.luau:1:1: lint[x]: y",
            "thread 'main' panicked at src/lib.rs:1",
        ])
        self.assertEqual([line.split()[2] for line in agent.events(text)], ["pointer", "popup", "action", "panicked"])

    def test_only_a_name_it_made_can_be_closed(self):
        for name in ("agent-1f2e",):
            self.assertTrue(agent.NAME.fullmatch(name))
        for name in ("Default", "../x", "agent-", "agent-1f2e/..", "*"):
            self.assertFalse(agent.NAME.fullmatch(name))


if __name__ == "__main__":
    unittest.main()
