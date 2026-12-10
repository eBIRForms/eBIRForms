#!/usr/bin/env python3
"""Tests for arbitrate_sweep.classify strict key accounting."""
import os, sys
sys.path.insert(0, os.path.dirname(__file__))
from arbitrate_sweep import classify

def test_capture_only_key_is_not_blessed():
    # key present only in the capture: never an MSHTA-ARTIFACT, flagged CAPTURE-ONLY
    counts, detail = classify(rt={}, oracle={'k1': 'x'}, buwiz={'k1': 'x'})
    assert counts['CAPTURE-ONLY'] == 1, counts
    assert counts['MSHTA-ARTIFACT'] == 0, counts

def test_missing_capture_key_is_an_error():
    # capture has a key the buwiz plaintext lacks: an error row, not silence
    counts, detail = classify(rt={'k1': 'x'}, oracle={'k1': 'x'}, buwiz={})
    assert counts['CAPTURE-MISSING-KEY'] == 1, counts
    assert any('ERROR' in d for d in detail), detail

def test_runtime_only_key_is_a_difference():
    # key present only in the runtime execution: a RUNTIME-ONLY difference
    counts, detail = classify(rt={'k2': 'y'}, oracle={}, buwiz={'k2': 'y'})
    assert counts['RUNTIME-ONLY'] == 1, counts
    assert counts['AGREE'] == 0, counts

def test_buwiz_only_key_is_a_difference():
    # key present only in the buwiz plaintext: a difference, never silent AGREE
    counts, detail = classify(rt={}, oracle={}, buwiz={'k3': 'z'})
    assert counts['BUWIZ-ONLY'] == 1, counts
    assert counts['AGREE'] == 0, counts

def test_artifact_classification_still_works():
    counts, _ = classify(rt={'k': '1'}, oracle={'k': '2'}, buwiz={'k': '1'})
    assert counts['MSHTA-ARTIFACT'] == 1, counts
    counts, _ = classify(rt={'k': '2'}, oracle={'k': '2'}, buwiz={'k': '1'})
    assert counts['REAL-DEFECT'] == 1, counts

if __name__ == '__main__':
    test_capture_only_key_is_not_blessed()
    test_missing_capture_key_is_an_error()
    test_runtime_only_key_is_a_difference()
    test_buwiz_only_key_is_a_difference()
    test_artifact_classification_still_works()
    print('arbitrate_sweep tests: 5 passed')
