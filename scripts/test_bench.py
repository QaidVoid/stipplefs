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
