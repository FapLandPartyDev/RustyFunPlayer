"""Bind the narrowly approved NaN variants to the original reviewed observations."""

import hashlib
import json


def _load(root, record):
    path = (root / record["path"]).resolve()
    if not path.is_relative_to(root) or not path.is_file():
        raise ValueError("missing original NaN evidence")
    if hashlib.sha256(path.read_bytes()).hexdigest() != record["sha256"]:
        raise ValueError(f"original NaN evidence changed: {record['path']}")
    return path.read_text()


def _nan(bits):
    value = int(bits, 16)
    return (
        len(bits) == 16
        and value & 0x7FF0000000000000 == 0x7FF0000000000000
        and bool(value & 0x000FFFFFFFFFFFFF)
    )


def check_nan_evidence(root, upstream):
    metadata = json.loads((root / "parity/nan-oracle.json").read_text())
    if metadata["upstream"] != upstream:
        raise ValueError("observed NaN baseline differs")
    if set(metadata["fixtures"]) != {"parity/fixtures/upstream-nan-variants.json"} or set(
        metadata["source"]
    ) != {"tools/oracle/EngineSource.cs"}:
        raise ValueError("observed NaN source or fixture binding differs")
    for relative, checksum in (metadata["fixtures"] | metadata["source"]).items():
        _load(root, {"path": relative, "sha256": checksum})
    files = metadata["origin"]["files"]
    if set(files) != {"observations", "inputs", "review"}:
        raise ValueError("original NaN evidence roles differ")
    original = json.loads(_load(root, files["observations"]))
    inputs = [json.loads(line) for line in _load(root, files["inputs"]).splitlines()]
    review = json.loads(_load(root, files["review"]))
    if review["warmup_changed_identical_cases"] != 4:
        raise ValueError("original NaN review scope differs")
    for role, field in (
        ("observations", "observationSha256"),
        ("inputs", "inputSha256"),
        ("review", "reviewReportSha256"),
    ):
        if files[role]["sha256"] != metadata["origin"][field]:
            raise ValueError("original NaN origin hash differs")
    for role, original_name in (
        ("observations", "warmup-differences.json"),
        ("inputs", "minimal-cases.jsonl"),
    ):
        if files[role]["sha256"] != review["evidence_sha256"][original_name]:
            raise ValueError("original NaN review attests different evidence")
    if (
        metadata["source"]["tools/oracle/EngineSource.cs"]
        != review["source_sha256"]["tools/oracle/EngineSource.cs"]
        or metadata["origin"]["referenceAssemblySha256"]
        != review["evidence_sha256"]["dotnet/bin/Release/net9.0/Probe.dll"]
    ):
        raise ValueError("original NaN review attests different source or assembly")
    fixture = json.loads((root / "parity/fixtures/upstream-nan-variants.json").read_text())
    if fixture["upstream"] != upstream or fixture["runtime"] != metadata["runtime"]:
        raise ValueError("observed NaN fixture environment differs")
    by_name = {item["name"]: item for item in inputs}
    observations = {item["name"]: item for item in original}
    names = [item["input"]["name"] for item in fixture["cases"]]
    if (
        len(by_name) != len(inputs)
        or len(names) != 4
        or len(set(names)) != 4
        or set(names) != set(observations)
        or len(original) != 4
    ):
        raise ValueError("observed NaN case identities differ")
    for case in fixture["cases"]:
        name = case["input"]["name"]
        observation = observations[name]
        if case["input"] != by_name[name] or any(
            case[phase] != observation[phase] for phase in ("before", "after")
        ):
            raise ValueError(f"NaN fixture differs from original evidence: {name}")
        if [axis["id"] for axis in case["input"]["axes"]] != ["L0", "R0", "V0"]:
            raise ValueError("observed NaN input axes differ")
        before, after = case["before"], case["after"]
        if len(before) != 1 or len(after) != 1:
            raise ValueError("observed NaN tick count differs")
        for trace in (before[0], after[0]):
            if [axis["Axis"] for axis in trace["states"]] != ["L0", "R0", "V0"]:
                raise ValueError("observed NaN output axes differ")
        cold, warm = (trace[0]["states"][0]["State"]["ScriptValue"] for trace in (before, after))
        if cold == warm or not _nan(cold) or not _nan(warm):
            raise ValueError("observed variation is not two distinct NaNs")
        # Compare the complete traces after replacing exactly the recorded field.
        after[0]["states"][0]["State"]["ScriptValue"] = cold
        if before != after:
            raise ValueError("original NaN variation affects another field")
