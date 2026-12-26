import importlib.util
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("synthetic_compare", Path(__file__).with_name("compare.py"))
cmp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cmp)


def result(overall=0.9, nid=0.9, table=0.8, heading=0.8):
    return {"dev": {
        "documents": 630, "overall": overall, "nid": nid,
        "table_cell_f1": table, "heading_f1": heading,
        "table_detection_precision": 0.8, "table_detection_recall": 0.8,
        "number_precision": 1.0, "number_recall": 1.0,
    }}


class GateTests(unittest.TestCase):
    def test_no_regression_passes(self):
        self.assertTrue(cmp.compare(result(), result())["accepted"])

    def test_small_regression_rejected(self):
        got = cmp.compare(result(), result(overall=0.89))
        self.assertFalse(got["accepted"])
        self.assertTrue(any("overall" in x for x in got["reasons"]))

    def test_require_improvement(self):
        self.assertFalse(cmp.compare(result(), result(), True)["accepted"])
        self.assertTrue(cmp.compare(result(), result(overall=0.91), True)["accepted"])


if __name__ == "__main__":
    unittest.main()
