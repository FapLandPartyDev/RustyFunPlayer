#!/usr/bin/env python3
"""Check oracle integrity and enforce the selected acceptance scope."""

import argparse
import hashlib
import json
import tarfile
from contextlib import nullcontext

from artifacts import (
    bundle_manifest,
    inspect_archive,
    restore_reviewed_archive,
    reviewed_artifact,
    verify_artifact,
    verify_linux_elf,
    verify_source_archive,
)
from inventory import ROOT, UPSTREAM, inventory
from nan import check_nan_evidence
from review_pins import check_review_pins
from subject import manifest as source_manifest
from subject import manifest_digest
from subject import subject_digest as canonical_subject_digest
from ui_evidence import matched_image_size

UI_STANDARD = "as-close-as-possible-minor-deviations-only"


def load(relative):
    return json.loads((ROOT / relative).read_text())


def file_at(relative):
    path = (ROOT / relative).resolve()
    if not path.is_relative_to(ROOT) or not path.is_file():
        raise ValueError(f"missing repository file: {relative}")
    return path


def digest(path):
    with path.open("rb") as contents:
        return hashlib.file_digest(contents, "sha256").hexdigest()


def requirements(document, phase):
    result = []
    for line in (ROOT / document).read_text().splitlines():
        if line.startswith(("- [ ] ", "- [x] ")):
            description = line[6:]
            identity = hashlib.sha256(description.encode()).hexdigest()[:12]
            result.append({"id": phase + "." + identity, "description": description})
    if not result:
        raise ValueError(f"{phase} requirements are empty")
    return result


def subject_digest():
    return canonical_subject_digest(ROOT)


def check_integrity():
    patreon_inventory()
    snapshot = load("parity/upstream-snapshot.json")
    if snapshot["upstream"] != UPSTREAM:
        raise ValueError("snapshot baseline differs")
    source = ROOT / "reference/upstream"
    actual = {
        file.relative_to(source).as_posix(): digest(file)
        for file in sorted(source.rglob("*"))
        if file.is_file()
    }
    if actual != snapshot["files"]:
        raise ValueError("untouched upstream snapshot changed")

    expected = inventory()
    recorded = load("parity/ui-manifest.json")
    if recorded["upstream"] != UPSTREAM or recorded["views"] != expected["views"]:
        raise ValueError("UI baseline or source hashes differ")
    # Compare all source-derived data. Coverage cannot hide a missing control or waive it.
    source_fields = ("id", "view", "kind", "attributes", "text", "required")
    baseline = [{key: row[key] for key in source_fields} for row in expected["controls"]]
    coverage = [{key: row[key] for key in source_fields} for row in recorded["controls"]]
    if coverage != baseline:
        raise ValueError("required UI inventory differs from untouched source")
    identities = [row["id"] for row in recorded["controls"]]
    if len(set(identities)) != len(identities):
        raise ValueError("UI control identifiers are not unique")
    oracle = load("parity/oracle.json")
    if oracle["upstream"] != UPSTREAM:
        raise ValueError("behavioral oracle baseline differs")
    release = load("reference/windows-1.32.1/native-initial/reference-summary.json")
    dependencies = oracle.get("dependencies", {})
    if set(dependencies) != {"Newtonsoft.Json", "NLog"}:
        raise ValueError("behavioral oracle release dependency pins are incomplete")
    for name, pin in dependencies.items():
        if pin["sha256"] != release["installedReleaseFiles"][name + ".dll"]:
            raise ValueError(f"oracle {name} hash differs from authenticated release")
        for project in ("oracle", "woven-oracle"):
            locked = load(f"tools/{project}/packages.lock.json")["dependencies"]["net9.0"]
            if locked[name]["resolved"] != pin["version"]:
                raise ValueError(f"{project} {name} dependency differs from release pin")
    for fixture, checksum in (oracle["fixtures"] | oracle["inputs"]).items():
        if digest(file_at(fixture)) != checksum:
            raise ValueError(f"oracle fixture changed without regeneration: {fixture}")
    check_nan_evidence(ROOT, UPSTREAM)
    current, historical = check_review_pins(ROOT)
    print(
        f"Oracle integrity: {len(actual)} upstream files, {len(recorded['views'])} views, "
        f"{len(coverage)} source UI entries"
    )
    print(f"Review pins: {len(current)} records match the tree, {len(historical)} marked historical")
    return recorded


def check_evidence(
    ids,
    requirement,
    subject,
    implementation=None,
    *,
    expected_build=None,
    expected_kind=None,
    expected_inputs=None,
):
    if not ids:
        return False
    for relative in ids:
        evidence = json.loads(file_at(relative).read_text())
        if evidence.get("upstream") != UPSTREAM or evidence.get("status") != "pass":
            return False
        if requirement not in evidence.get("covers", []):
            return False
        build = evidence.get("build", {})
        if expected_build and any(build.get(key) != value for key, value in expected_build.items()):
            return False
        if expected_kind and evidence.get("kind") != expected_kind:
            return False
        if build.get("subject") != subject or not all(
            build.get(key) for key in ("target", "environment", "command", "toolchain")
        ):
            return False
        if not evidence.get("command") or not evidence.get("inputs") or not evidence.get("outputs"):
            return False
        for field in ("inputs", "outputs"):
            for path, checksum in evidence[field].items():
                if digest(file_at(path)) != checksum:
                    return False
        if implementation and implementation not in evidence["inputs"]:
            return False
        if expected_inputs and any(
            evidence["inputs"].get(path) != checksum for path, checksum in expected_inputs.items()
        ):
            return False
    return True


def superseded_requirements(manifest, baseline, current, policy):
    """Retire only named historical rows with a still-required current contract."""
    if policy.get("schema") != 1 or policy.get("target") != "1.34.6":
        raise ValueError("unsupported final-version requirement policy")
    historical = {row["id"] for row in manifest["controls"] + baseline["requirements"]}
    replacements = {row["id"] for row in current["requirements"]}
    retired = set()
    for row in policy["superseded"]:
        identity = row["id"]
        if (
            identity not in historical
            or identity in retired
            or row["replacement"] not in replacements
            or not row.get("reason")
            or not row.get("source", "").startswith("https://")
        ):
            raise ValueError("invalid final-version requirement replacement")
        retired.add(identity)
    return retired


def validate_workflow_scope(scopes, retained):
    if not isinstance(scopes, dict):
        raise ValueError("invalid retained Linux workflow scope")
    for identity, scope in scopes.items():
        if (
            identity not in retained
            or not isinstance(scope, dict)
            or any(
                not isinstance(scope.get(field), str) or not scope[field].strip()
                for field in ("retained", "excluded")
            )
        ):
            raise ValueError(f"invalid retained Linux workflow scope for {identity}")


def release_exclusions(manifest):
    baseline = load("parity/acceptance.json")
    current = patreon_inventory()
    policy = load("parity/requirements-policy.json")
    retired = superseded_requirements(manifest, baseline, current, policy)
    baseline_ids = {row["id"] for row in baseline["requirements"]}
    current_ids = {row["id"] for row in current["requirements"]}
    control_ids = {row["id"] for row in manifest["controls"]}
    replaced_by = {row["replacement"] for row in policy["superseded"]}
    excluded_current = set()
    excluded_views = set()
    integrations = set()
    for row in policy["userExcluded"]:
        integration = row["integration"]
        historical = set(row["baseline"])
        final = set(row["patreon"])
        views = set(row["views"])
        raw_controls = row.get("controls", [])
        controls = set(raw_controls)
        if (
            not integration
            or integration in integrations
            or not row["reason"]
            or not historical.issubset(baseline_ids)
            or historical & retired
            or not final.issubset(current_ids)
            or final & (excluded_current | replaced_by)
            or not views.issubset(manifest["views"])
            or views & excluded_views
            or len(controls) != len(raw_controls)
            or not controls.issubset(control_ids)
            or controls & retired
            or not (historical or final or views or controls)
        ):
            raise ValueError(f"invalid user exclusion for {integration}")
        integrations.add(integration)
        retired.update(historical)
        retired.update(controls)
        excluded_current.update(final)
        excluded_views.update(views)
    retired.update(row["id"] for row in manifest["controls"] if row["view"] in excluded_views)
    if resources := policy.get("historicalWpfKinds"):
        raw_kinds = resources["kinds"]
        kinds = set(raw_kinds)
        active = set(resources["retainedRequirements"])
        known = {control["kind"] for control in manifest["controls"]}
        infrastructure = {"Application", "ApplicationLoader", "BindingProxy", "Bootstrapper"}
        if (
            not resources.get("reason")
            or not kinds
            or len(kinds) != len(raw_kinds)
            or not kinds.issubset(known)
            or any(kind not in infrastructure and not kind.endswith("Converter") for kind in kinds)
            or not active
            or not active.issubset(baseline_ids - retired)
        ):
            raise ValueError("invalid historical WPF resource policy")
        retired.update(control["id"] for control in manifest["controls"] if control["kind"] in kinds)
    validate_workflow_scope(policy.get("linuxWorkflowScope", {}), baseline_ids - retired)
    return retired, excluded_current


def linux_baseline_exclusions(manifest, retired):
    policy = load("parity/requirements-policy.json")
    scope = policy["linuxBaseline"]
    if scope["target"] != "1.32.1" or not isinstance(scope["reason"], str) or not scope["reason"].strip():
        raise ValueError("invalid Linux baseline scope")
    requirements = {row["id"] for row in load("parity/acceptance.json")["requirements"]}
    controls = {row["id"] for row in manifest["controls"]}
    for field, known in (
        ("requirements", requirements - retired),
        ("controls", controls - retired),
        ("views", manifest["views"]),
    ):
        entries = scope[field]
        if (
            not isinstance(entries, list)
            or any(not isinstance(entry, str) for entry in entries)
            or len(set(entries)) != len(entries)
            or not set(entries).issubset(known)
        ):
            raise ValueError(f"invalid Linux baseline {field} exclusions")
    validate_workflow_scope(scope["workflowScope"], requirements - retired - set(scope["requirements"]))
    linux_review_states(policy)
    return (
        retired
        | set(scope["requirements"])
        | set(scope["controls"])
        | {row["id"] for row in manifest["controls"] if row["view"] in scope["views"]}
    )


def linux_review_states(policy):
    baseline = policy["uiReview"]["requiredStates"]["baseline"]
    omitted = policy["linuxBaseline"]["uiStates"]
    if (
        not isinstance(baseline, list)
        or not isinstance(omitted, list)
        or any(not isinstance(state, str) or not state.strip() for state in baseline + omitted)
        or len(set(baseline)) != len(baseline)
        or len(set(omitted)) != len(omitted)
        or not set(omitted) < set(baseline)
    ):
        raise ValueError("invalid Linux baseline UI state exclusions")
    return [state for state in baseline if state not in omitted]


def check_baseline(manifest, subject, retired=frozenset(), *, ui_scope="baseline"):
    failures = []
    acceptance = load("parity/acceptance.json")
    for control in manifest["controls"]:
        if control["id"] in retired:
            continue
        implementation = control.get("implementation")
        if not implementation or not check_evidence(
            control["evidence"], control["id"], subject, implementation, expected_kind="execution"
        ):
            failures.append(control["id"])
        else:
            file_at(implementation)
    if acceptance["upstream"] != UPSTREAM:
        raise ValueError("acceptance baseline differs")
    recorded = [{key: row[key] for key in ("id", "description")} for row in acceptance["requirements"]]
    if recorded != requirements("docs/UPSTREAM-INVENTORY.md", "baseline"):
        raise ValueError("acceptance requirements differ from the baseline checklist")
    for requirement in acceptance["requirements"]:
        if requirement["id"] in retired:
            continue
        if requirement["status"] != "pass" or not check_evidence(
            requirement["evidence"], requirement["id"], subject, expected_kind="execution"
        ):
            failures.append(requirement["id"])
    review = acceptance["review"]
    execution = [
        row["evidence"]
        for row in manifest["controls"] + acceptance["requirements"]
        if row["id"] not in retired
    ]
    if review["verdict"] != "pass" or not check_review(
        review, "independent-review", subject, execution, ui_required=True, ui_scope=ui_scope
    ):
        failures.append("independent adversarial review")
    name = "Linux 1.32.1 parity" if ui_scope == "linux-baseline" else "Baseline parity"
    if failures:
        summary = f"{name}: FAIL ({len(failures)} missing or unverified requirements)"
        raise ValueError("\n".join([summary, *(f"  {failure}" for failure in failures[:12])]))
    print(f"{name}: PASS")


def check_milestone(name, subject):
    milestones = load("parity/milestones.json")["milestones"]
    if name not in milestones:
        raise ValueError(f"unknown milestone: {name}")
    milestone = milestones[name]
    rows = milestone["requirements"]
    scope = load("parity/requirements-policy.json")["milestones"][name]
    if not rows or [row["id"] for row in rows] != scope:
        raise ValueError("milestone requirements differ from the source-bound scope")
    failures = [
        row["id"]
        for row in rows
        if row["status"] != "pass"
        or not check_evidence(row["evidence"], row["id"], subject, expected_kind="execution")
    ]
    review = milestone["review"]
    if review["verdict"] != "pass" or not check_review(
        review,
        f"milestone-review.{name}",
        subject,
        [row["evidence"] for row in rows],
        ui_required=any(row["id"].endswith(".ui") for row in rows),
        ui_scope=name,
    ):
        failures.append("independent milestone review")
    if failures:
        raise ValueError(f"Milestone {name}: FAIL ({', '.join(failures)})")
    print(f"Milestone {name}: PASS (scoped; full release remains a separate gate)")


def check_review(review, requirement, subject, executions, *, ui_required=False, ui_scope="baseline"):
    paths = {path for group in executions for path in group}
    if not paths or paths.intersection(review["evidence"]):
        return False
    valid = check_evidence(
        review["evidence"],
        requirement,
        subject,
        expected_kind="independent-review",
        expected_inputs={path: digest(file_at(path)) for path in paths},
    )
    return valid and (not ui_required or check_ui_review(review["evidence"], ui_scope))


def check_ui_review(paths, scope):
    """Bind paired visual evidence and functional verdicts to the review.

    These records do not establish their own truth: the independent reviewer
    must inspect the matched captures and exercise the actual interactions.
    """
    policy = load("parity/requirements-policy.json")
    states_by_scope = policy.get("uiReview", {}).get("requiredStates", {})
    required = linux_review_states(policy) if scope == "linux-baseline" else states_by_scope.get(scope)
    if (
        policy.get("uiStandard") != UI_STANDARD
        or not isinstance(required, list)
        or not required
        or any(not isinstance(state, str) or not state.strip() for state in required)
        or len(set(required)) != len(required)
    ):
        return False
    covered = set()
    paired_states = {}
    assessed = False
    for path in paths:
        record = json.loads(file_at(path).read_text())
        if "ui" not in record:
            continue
        ui = record["ui"]
        if not isinstance(ui, dict) or any(
            ui.get(key) != expected
            for key, expected in (("standard", UI_STANDARD), ("visual", "pass"), ("functional", "pass"))
        ):
            return False
        comparisons, deviations = ui.get("comparisons"), ui.get("deviations")
        if not isinstance(comparisons, list) or not comparisons or not isinstance(deviations, list):
            return False
        states = set()
        for comparison in comparisons:
            if not isinstance(comparison, dict):
                return False
            state = comparison.get("state")
            reference, candidate = comparison.get("reference"), comparison.get("candidate")
            matched = comparison.get("matchedState", {})
            if (
                not isinstance(state, str)
                or not state
                or state in states
                or not reference
                or not candidate
                or file_at(reference) == file_at(candidate)
                or record["inputs"].get(reference) != digest(file_at(reference))
                or record["outputs"].get(candidate) != digest(file_at(candidate))
                or not isinstance(matched, dict)
                or not matched_image_size(file_at(reference), file_at(candidate), matched)
            ):
                return False
            pair = (digest(file_at(reference)), digest(file_at(candidate)))
            equivalent = comparison.get("equivalentTo")
            if pair in paired_states:
                # Some lifecycle states really render identically. Reusing a
                # capture pair needs an explicit independent-review rationale;
                # copying the same files under new names is not new coverage.
                if (
                    not isinstance(equivalent, dict)
                    or equivalent.get("state") != paired_states[pair]
                    or not isinstance(equivalent.get("reason"), str)
                    or not equivalent["reason"].strip()
                ):
                    return False
            elif equivalent is not None:
                return False
            else:
                paired_states[pair] = state
            states.add(state)
        for deviation in deviations:
            if (
                not isinstance(deviation, dict)
                or deviation.get("severity") != "minor"
                or deviation.get("state") not in states
                or not deviation.get("description")
                or not deviation.get("reason")
            ):
                return False
        covered.update(states)
        assessed = True
    return assessed and set(required).issubset(covered)


def patreon_inventory():
    acceptance = load("parity/patreon-acceptance.json")
    recorded = [{key: row[key] for key in ("id", "description")} for row in acceptance["requirements"]]
    if recorded != requirements("docs/PATREON-CHECKLIST.md", "patreon"):
        raise ValueError("Patreon acceptance differs from the recorded feature delta")
    return acceptance


def check_patreon(subject, excluded):
    acceptance = patreon_inventory()
    active = [row for row in acceptance["requirements"] if row["id"] not in excluded]
    failures = [
        row["id"]
        for row in active
        if row["status"] != "pass"
        or not check_evidence(row["evidence"], row["id"], subject, expected_kind="execution")
    ]
    if acceptance["review"]["verdict"] != "pass" or not check_review(
        acceptance["review"],
        "patreon-review",
        subject,
        [row["evidence"] for row in active],
        ui_required=True,
        ui_scope="patreon",
    ):
        failures.append("independent Patreon feature review")
    if failures:
        raise ValueError(f"Patreon parity: FAIL ({len(failures)} missing or unverified requirements)")
    print("Patreon parity: PASS")


def check_release_requirements(manifest, subject, baseline_exclusions, patreon_exclusions):
    failures = []
    for check, arguments in (
        (check_baseline, (manifest, subject, baseline_exclusions)),
        (check_patreon, (subject, patreon_exclusions)),
    ):
        try:
            check(*arguments)
        except ValueError as error:
            failures.append(str(error))
    if failures:
        raise ValueError("\n".join(failures))


def check_delivery(args, files, subject):
    record = load("parity/artifact-acceptance.json")
    if args.staged:
        reviewed = reviewed_artifact(record, args.artifact_target, subject)
        payload = restore_reviewed_archive(ROOT, args.archive, reviewed.get("archive"))
    else:
        payload = nullcontext(inspect_archive(ROOT, args.archive))
    with payload as archive:
        bundle = bundle_manifest(ROOT)
        verify_source_archive(ROOT, files)
        if args.staged:
            verify_linux_elf(file_at(args.artifact), args.artifact_target)
        verify_artifact(
            record,
            path=args.artifact,
            target=args.artifact_target,
            subject=subject,
            bundle=bundle,
            archive=archive,
            evidence=check_evidence,
        )
        print(f"Reviewed delivery archive for {args.artifact_target}: PASS")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    scope = parser.add_mutually_exclusive_group()
    scope.add_argument("--release", action="store_true")
    scope.add_argument("--baseline", action="store_true")
    scope.add_argument(
        "--linux-baseline", action="store_true", help="check retained Linux baseline workflows"
    )
    parser.add_argument("--milestone", help="verify one scoped tested milestone before committing")
    parser.add_argument("--subject", action="store_true", help="print the current acceptance subject digest")
    parser.add_argument("--artifact", help="verify the exact packaged binary before delivery")
    parser.add_argument("--artifact-target", help="Rust target triple for --artifact")
    parser.add_argument("--archive", help="exact mode-preserving archive to deliver")
    parser.add_argument(
        "--staged", action="store_true", help="verify an independently reviewed archive without rebuilding"
    )
    args = parser.parse_args()
    if args.staged and not args.artifact:
        parser.error("--staged requires --artifact")
    artifact_arguments = (args.artifact, args.artifact_target, args.archive)
    if any(artifact_arguments) and (not all(artifact_arguments) or not (args.release or args.linux_baseline)):
        parser.error(
            "--artifact, --artifact-target and --archive must be supplied together "
            "with --linux-baseline or --release"
        )
    try:
        manifest = check_integrity()
        baseline_exclusions, patreon_exclusions = release_exclusions(manifest)
        if args.subject:
            print(subject_digest())
        if args.milestone:
            check_milestone(args.milestone, subject_digest())
        if args.release or args.baseline or args.linux_baseline:
            files = source_manifest(ROOT) if args.artifact else None
            subject = manifest_digest(files) if files is not None else subject_digest()
            if args.release:
                check_release_requirements(manifest, subject, baseline_exclusions, patreon_exclusions)
            elif args.linux_baseline:
                exclusions = linux_baseline_exclusions(manifest, baseline_exclusions)
                check_baseline(manifest, subject, exclusions, ui_scope="linux-baseline")
            else:
                check_baseline(manifest, subject)
            if args.artifact:
                check_delivery(args, files, subject)
    except (KeyError, OSError, TypeError, ValueError, tarfile.TarError) as error:
        parser.exit(1, f"Parity check failed: {error}\n")


if __name__ == "__main__":
    main()
