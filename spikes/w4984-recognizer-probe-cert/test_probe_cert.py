from probe_cert import RevisionClass, decode_single_fault, find_min_pack, run_experiment


def test_single_fault_recovery_synthetic():
    universe = ["t0", "t1", "t2", "t3", "t4", "t5"]
    classes = [
        RevisionClass("A", "111", frozenset(["t0", "t1", "t2"])),
        RevisionClass("B", "222", frozenset(["t3", "t4", "t5"])),
        RevisionClass("C", "333", frozenset(["t0", "t3"])),
    ]
    cert = find_min_pack(universe, classes, min_dist=3, max_k=6)
    assert cert is not None
    for cls in classes:
        truth = {t: (t in cls.tags) for t in cert}
        for flip in cert:
            corrupted = dict(truth)
            corrupted[flip] = not corrupted[flip]
            assert decode_single_fault(corrupted, classes, cert) == cls.class_id


def test_experiment_artifact():
    res = run_experiment()
    assert res["corpus_classes"] >= 2
    if res["distance3_cert_size"] is not None:
        assert res["single_fault_recovered"] == res["single_fault_trials"]
