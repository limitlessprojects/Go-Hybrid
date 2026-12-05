# W-5091 Spike — Replacing N5 with Defaultability and Definite Initialization

- **Issue:** [#5091](https://github.com/limitlessprojects/Go-Hybrid/issues/5091)
- **Spike directory:** `spikes/w5091-defaultability-di/`
- **Verifier CLI:** `python3 spikes/w5091-defaultability-di/defaultability_di.py --check`
- **Test suite:** `python3 -m unittest discover -s spikes/w5091-defaultability-di/tests -p 'test_*.py' -v`

This isolated reference model tests the core claim in #5091: nondefaultable
values should be constructed on every reachable path rather than repaired at
an open-ended set of N5 allocation sites. It implements a structural
defaultability judgment (including recursive named types) and a path-sensitive
definite-initialization analysis over a typed control-flow fragment.

The generated corpus, exhaustive path oracle, negative controls, and live-Go
canary use map-valued bindings because writing to an uninitialized map is an
observable Go panic. The emitted code contains no N5 auto-allocation prelude.
This spike does **not** modify the Hybrid compiler and makes no production
readiness or corpus-migration claim.
