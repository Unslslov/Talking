"""Join a single isolated local run to its serial GPU request log, in order."""
import csv
import json
import statistics
import sys
from pathlib import Path


def report(samples, server_log, output):
    rows = json.loads(samples.read_text(encoding="utf-8"))
    data = server_log.read_bytes()
    text = data.decode("utf-16" if data.startswith(b"\xff\xfe") else "utf-8")
    gpu = [json.loads(line) for line in text.splitlines() if line.startswith('{"usage"')]
    cases = ["extract", "sum", "deduplicate", "sort", "replace"]
    adapters = ["direct", "harness"]
    order = [(n+1, case, adapters[(i+n+j) % 2])
             for n in range(5) for i, case in enumerate(cases) for j in range(2)]
    if [(r["round"], r["case"], r["adapter"]) for r in rows] != order or len(gpu) != len(rows):
        raise ValueError("Expected five complete alternating pairs per task and one GPU log per request")
    results = []
    for r, entry in zip(rows, gpu):
        m, usage = r["metrics"], entry["usage"]
        if (len(m["calls"]) != 1 or m["calls"][0]["kind"] != r["adapter"]
                or r["model"] != "Qwen2.5-1.5B-Instruct"
                or m["tokens"] not in (None, usage["total_tokens"])
                or usage["prompt_tokens"] + usage["completion_tokens"] != usage["total_tokens"]):
            raise ValueError("Model, call sequence or token counts do not match")
        results.append(dict(
            round=r["round"], case=r["case"], adapter=r["adapter"],
            outcome="ok" if r["ok"] else "error" if r["error"] else "mismatch",
            elapsed_ms=m["ms"], first_in_call_ms=m["calls"][0]["first"],
            calls=len(m["calls"]), captured=m["captured"], sent=m["sent"],
            client_tokens=m["tokens"], **usage))
    with output.open("w", newline="", encoding="utf-8") as f:
        writer = csv.DictWriter(f, fieldnames=results[0])
        writer.writeheader()
        writer.writerows(results)
    for case in [*cases, "all"]:
        for name in adapters:
            group = [r for r in results if r["adapter"] == name and case in (r["case"], "all")]
            times = [r["elapsed_ms"] for r in group]
            print(case, name, sum(r["outcome"] == "ok" for r in group),
                  sum(r["outcome"] == "error" for r in group),
                  statistics.median(times), max(times),
                  sum(r["total_tokens"] for r in group),
                  sum(r["client_tokens"] is not None for r in group))


if __name__ == "__main__":
    report(*(Path(v) for v in sys.argv[1:]))
