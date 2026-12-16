import importlib.util
from pathlib import Path
import tempfile
import unittest
spec = importlib.util.spec_from_file_location("maintenance", Path(__file__).resolve().parents[1] / "scripts/maintenance.py")
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)
class CleanupTests(unittest.TestCase):
    def test_refuses_symlink(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / "other").mkdir()
            (p / "target").symlink_to(p / "other")
            with self.assertRaises(ValueError): m.clean(p)
            self.assertTrue((p / "other").exists())
    def test_preserves_unrecognized_directory(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / "target").mkdir()
            with self.assertRaises(ValueError): m.clean(p)
            self.assertTrue((p / "target").exists())
