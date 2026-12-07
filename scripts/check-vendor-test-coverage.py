#!/usr/bin/env python3
"""Require successful vendor cases in nextest JUnit reports (ADR-0057, #454)."""

import argparse
from pathlib import Path
import sys
import xml.etree.ElementTree as ET

REQUIRED = {
    ("tessera-ingest", "dicom::tests::golden_dicom_ingest_is_deterministic_and_pinned"),
    (
        "tessera-ingest",
        "ge_hdf5::tests::ingest_3p_transposes_to_columns_and_builds_listmode",
    ),
    (
        "tessera-ingest",
        "engine::tests::run_synthetic_spec_seals_a_collection_chain_verifies_and_is_deterministic",
    ),
    (
        "tessera-cli::bin/tessera",
        "tests::ingest_dicom_series_deidentify_with_source_label_seals_product",
    ),
    ("tessera-cli::bin/tessera", "tests::ingest_ge_hdf5_then_verify_and_schema"),
}


def emit(message, *, error=False):
    """Emit the gate's result or failure diagnostic for CI logs."""
    stream = sys.stderr if error else sys.stdout
    print(message, file=stream)  # guardrails-ok: CI gate output


def missing_cases(reports):
    """Only executed, successful cases count; a skipped or failed case is insufficient."""
    passed = {
        (case.get("classname"), case.get("name"))
        for report in reports
        for case in report.iter("testcase")
        if not any(
            case.find(tag) is not None for tag in ("skipped", "failure", "error")
        )
    }
    return REQUIRED - passed


def self_test():
    """Exercise missing, skipped and unsuccessful vendor cases as negative controls."""
    report = ET.Element("testsuite")
    for classname, name in sorted(REQUIRED):
        ET.SubElement(report, "testcase", classname=classname, name=name)
    assert not missing_cases([report])
    for case in list(report):
        identity = (case.get("classname"), case.get("name"))
        report.remove(case)
        assert missing_cases([report]) == {identity}
        report.append(case)
        for tag in ("skipped", "failure", "error"):
            child = ET.SubElement(case, tag)
            assert missing_cases([report]) == {identity}
            case.remove(child)
    assert missing_cases([]) == REQUIRED
    emit("vendor coverage guard: positive and negative controls passed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("reports", nargs="*", type=Path)
    args = parser.parse_args()
    if args.self_test:
        self_test()
        return 0
    if not args.reports:
        parser.error("at least one JUnit report is required")
    try:
        missing = missing_cases([ET.parse(path).getroot() for path in args.reports])
    except (OSError, ET.ParseError) as error:
        emit(f"vendor coverage guard: {error}", error=True)
        return 1
    if missing:
        for classname, name in sorted(missing):
            emit(
                f"vendor coverage guard: required test did not pass: {classname}::{name}",
                error=True,
            )
        return 1
    emit(f"vendor coverage guard: all {len(REQUIRED)} required tests passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
