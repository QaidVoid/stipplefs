"""Run with python3 scripts/test_bench.py."""

import unittest

from bench_common import bench_columns, parse_bench


SAMPLE = """open time 1.1 ms
first read 0.2 ms
first elapsed 1.0 s (100.0 reads/s)
first p50 12.5 us
first p90 80.0 us
first p99 150.0 us
repeat elapsed 0.2 s (500.0 reads/s)
repeat p50 2.0 us
repeat p90 4.0 us
repeat p99 9.0 us
"""


class BenchOutput(unittest.TestCase):
    def test_distinct_passes_and_missing_counters(self):
        first = parse_bench(0, SAMPLE, "")
        second = parse_bench(0, SAMPLE + "first cache hits 0\nrepeat cache hits 89\n", "")
        row = bench_columns(first, second)
        self.assertEqual(row["first_4k_rate"], 100)
        self.assertEqual(row["repeat_4k_rate"], 500)
        self.assertEqual(row["first_64k_p99_us"], 150)
        self.assertEqual(row["repeat_64k_p99_us"], 9)
        self.assertIsNone(row["first_4k_cache_hits"])
        self.assertEqual(row["first_64k_cache_hits"], 0)
        self.assertEqual(row["repeat_64k_cache_hits"], 89)

    def test_byte_counts_stay_apart_by_kind_and_pass(self):
        counts = {
            "first useful bytes": 4096, "first source bytes": 300, "first decoded bytes": 1048576,
            "repeat useful bytes": 4096, "repeat source bytes": 0, "repeat decoded bytes": 0,
        }
        lines = "".join(f"{label} {value}\n" for label, value in counts.items())
        row = bench_columns(parse_bench(0, SAMPLE + lines, ""), parse_bench(0, SAMPLE, ""))
        for label, value in counts.items():
            stage, name = label.split(" ", 1)
            column = f"{{}}_{name.replace(' ', '_')}"
            self.assertEqual(row[column.format(f"{stage}_4k")], value)
            self.assertIsNone(row[column.format(f"{stage}_64k")])

    def test_incomplete_or_ambiguous_timings_are_rejected(self):
        for sample in (
            SAMPLE.replace("first elapsed", "cold elapsed"),
            SAMPLE.replace("repeat p99 9.0 us", ""),
            SAMPLE + "first p50 25.0 us\n",
            SAMPLE.replace("12.5 us", "12.5 ms"),
        ):
            with self.subTest(sample=sample), self.assertRaises(ValueError):
                parse_bench(0, sample, "")

    def test_failed_command_cannot_supply_measurements(self):
        with self.assertRaisesRegex(ValueError, "bad image"):
            parse_bench(1, SAMPLE, "bad image")


if __name__ == "__main__":
    unittest.main()
