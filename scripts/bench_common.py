"""Parse the labelled output of stipple bench for both benchmark drivers."""

import re


PASSES = ("first", "repeat")
TIMINGS = ("elapsed_s", "rate", "p50_us", "p90_us", "p99_us")
COUNTERS = (
    "useful bytes", "source bytes", "decoded bytes",
    "cache hits", "cache misses", "decoded blocks", "lent blocks",
    "block fetches", "source calls", "resolve ns", "fetch ns", "source ns",
    "digest ns", "decode ns", "context ns", "copy ns",
)


def parse_bench(status, stdout, stderr):
    """Require a successful command and exactly one value per timing."""
    if status:
        raise ValueError(f"stipple bench exited {status}: {stderr.strip()}")

    def values(label, pattern, optional=False):
        matches = re.findall(rf"^{label}[ \t]+(.*)$", stdout, re.MULTILINE)
        if not matches and optional:
            return (None,)
        if len(matches) != 1:
            raise ValueError(f"expected one {label} line, got {len(matches)}")
        match = re.fullmatch(pattern, matches[0])
        if not match:
            raise ValueError(f"invalid {label} value {matches[0]!r}")
        return match.groups()

    number = r"(\d+(?:\.\d+)?)"
    result = {
        "open_ms": float(values("open time", number + " ms")[0]),
        "first_read_ms": float(values("first read", number + " ms")[0]),
    }
    for stage in PASSES:
        seconds, rate = values(stage + " elapsed", rf"{number} s \({number} reads/s\)")
        result[f"{stage}_elapsed_s"] = float(seconds)
        result[f"{stage}_rate"] = float(rate)
        for pct in (50, 90, 99):
            label = f"{stage} p{pct}"
            result[f"{stage}_p{pct}_us"] = float(values(label, number + " us")[0])
        for name in COUNTERS:
            value, = values(f"{stage} {name}", r"(\d+)", optional=True)
            result[f"{stage}_{name.replace(' ', '_')}"] = None if value is None else int(value)
    return result


def bench_columns(small=None, large=None):
    """Keep a stable CSV schema even on rows without random read data."""
    columns = {}
    fields = TIMINGS + tuple(name.replace(" ", "_") for name in COUNTERS)
    for size, sample in (("4k", small), ("64k", large)):
        for stage in PASSES:
            for field in fields:
                key = f"{stage}_{field}"
                columns[f"{stage}_{size}_{field}"] = None if sample is None else sample[key]
    return columns
