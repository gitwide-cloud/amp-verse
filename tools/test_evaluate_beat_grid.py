import copy
import itertools
import json
from pathlib import Path
import tempfile
import unittest

import evaluate_beat_grid as grid


def dataset():
    return {"version": 1, "tracks": [{"id": "synthetic", "reference": {
        "source": "synthetic", "beats": [0, .5, 1, 1.5, 2], "downbeats": [0, 2]},
        "candidates": {"exact": {"beats": [0, .5, 1, 1.5, 2], "downbeats": [0, 2]}}}]}


class BeatGridEvaluationTest(unittest.TestCase):
    def test_exact_grid_and_provenance(self):
        report = grid.evaluate(dataset())
        self.assertEqual(1, report["summary"]["exact"]["beat_macro_f1"])
        self.assertEqual(1, report["summary"]["exact"]["downbeat_macro_f1"])
        self.assertEqual(0, report["manual_tracks"])
        self.assertEqual(1, report["synthetic_tracks"])

    def test_matching_is_one_to_one_and_counts_extra_predictions(self):
        result = grid.score([0, 1], [0, .01, 1], .07)
        self.assertEqual(2, result["matched_events"])
        self.assertAlmostEqual(.8, result["f1"])
        self.assertEqual(0, grid.score([0, 1], [.2, 1.2], .07)["f1"])

    def test_ordered_match_has_maximum_cardinality_on_small_event_sets(self):
        for reference in itertools.combinations(range(5), 3):
            for predicted in itertools.combinations(range(5), 3):
                def best(i, j):
                    if i == len(reference) or j == len(predicted):
                        return 0
                    options = [best(i + 1, j), best(i, j + 1)]
                    if abs(reference[i] - predicted[j]) <= 1:
                        options.append(1 + best(i + 1, j + 1))
                    return max(options)
                self.assertEqual(best(0, 0), len(grid.matched_errors(reference, predicted, 1)))

    def test_correct_beats_do_not_hide_wrong_bar_phase(self):
        data = dataset()
        data["tracks"][0]["candidates"]["exact"]["downbeats"] = [.5, 2.5]
        result = grid.evaluate(data)["summary"]["exact"]
        self.assertEqual(1, result["beat_macro_f1"])
        self.assertEqual(0, result["downbeat_macro_f1"])

    def test_late_tempo_drift_is_visible(self):
        data = dataset()
        beats = [i * .5 for i in range(81)]
        track = data["tracks"][0]
        track["reference"]["beats"] = beats
        track["candidates"]["exact"]["beats"] = [t + max(0, t - 10) * .01 for t in beats]
        result = grid.evaluate(data)["tracks"][0]["candidates"]["exact"]
        self.assertEqual(1, result["quarters"][0]["f1"])
        self.assertLess(result["quarters"][3]["f1"], .5)

    def test_small_constant_offset_does_not_invent_quarter_boundary_drift(self):
        for offset in (-.02, .02):
            data = dataset();track = data["tracks"][0]
            track["reference"]["beats"] = [.1, .6, 1.1, 1.6, 2.1]
            track["candidates"]["exact"]["beats"] = [t + offset for t in track["reference"]["beats"]]
            result = grid.evaluate(data)["tracks"][0]["candidates"]["exact"]
            self.assertEqual(1, result["beats"]["f1"])
            self.assertTrue(all(q is None or q["f1"] == 1 for q in result["quarters"]))

    def test_missing_candidate_is_not_dropped_from_average(self):
        data = dataset()
        other = copy.deepcopy(data["tracks"][0]);other["id"] = "second"
        other["candidates"] = {"other": {"beats": [0, .5, 1, 1.5, 2]}}
        data["tracks"].append(other)
        result = grid.evaluate(data)["summary"]["exact"]
        self.assertEqual(1, result["tracks_provided"])
        self.assertEqual(2, result["tracks_total"])
        self.assertEqual(.5, result["beat_macro_f1"])

    def test_unknown_downbeats_are_unavailable_not_a_pass(self):
        data = dataset();data["tracks"][0]["reference"]["downbeats"] = None
        result = grid.evaluate(data)["summary"]["exact"]
        self.assertIsNone(result["downbeat_macro_f1"])
        self.assertEqual(0, result["downbeat_tracks"])

    def test_malformed_events_and_duplicate_identity_are_rejected(self):
        for invalid in ([0, 0], [1, 0], [True], [float("nan")], [float("inf")], [-1]):
            data = dataset();data["tracks"][0]["reference"]["beats"] = invalid
            with self.subTest(events=invalid), self.assertRaises(ValueError):
                grid.evaluate(data)
        data = dataset();data["tracks"] *= 2
        with self.assertRaises(ValueError): grid.evaluate(data)
        with self.assertRaises(ValueError): grid.evaluate(dataset(), min_time=100)

    def test_command_writes_new_report_and_preserves_input_and_existing_output(self):
        with tempfile.TemporaryDirectory() as folder:
            source, output = Path(folder)/"input.json", Path(folder)/"report.json"
            original = json.dumps(dataset());source.write_text(original, encoding="utf-8")
            self.assertEqual(0, grid.main([str(source), "--output", str(output)]))
            saved = output.read_bytes()
            for target in (source, output):
                with self.assertRaises(SystemExit) as error:
                    grid.main([str(source), "--output", str(target)])
                self.assertEqual(2, error.exception.code)
            self.assertEqual(original, source.read_text(encoding="utf-8"))
            self.assertEqual(saved, output.read_bytes())


if __name__ == "__main__":
    unittest.main()
