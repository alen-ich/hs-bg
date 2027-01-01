import tempfile
import unittest
from pathlib import Path

from bench import normalize
from fps import stats


class ProbeTest(unittest.TestCase):
    def test_exact_match(self):
        self.assertEqual(normalize("  ПОКАЖИ, ещё!"), "покажи еще")
        self.assertEqual(normalize("Show MATCH..."), "show match")
        self.assertNotEqual(normalize("Show bills"), "show builds")
        self.assertNotEqual(normalize(""), "show builds")

    def test_frame_intervals(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "capture.csv"
            path.write_text("Application,ProcessID,SwapChainAddress,FrameTime\n"
                            + "Other.exe,1,2,90\n"
                            + "Hearthstone.exe,2,3,10\n" * 98
                            + "Hearthstone.exe,2,3,20\n" * 2)
            self.assertEqual(stats(path), (1000 / 10.2, 20))
            with path.open("a") as stream:
                stream.write("Hearthstone.exe,2,4,10\n")
            with self.assertRaises(ValueError):
                stats(path)
