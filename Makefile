CARGO ?= cargo +stable
BENCH_LOCK := /tmp/nd7-bench.lock
BENCH_BASELINE := bench/baseline.json

.PHONY: check fmt clippy test bench bench-baseline

## Run the standard pre-commit checks.
check: fmt clippy test

## Verify formatting without editing files.
fmt:
	$(CARGO) fmt --check

## Run clippy across all targets with warnings as errors.
clippy:
	$(CARGO) clippy --all-targets -- -D warnings

## Run the full workspace test suite.
test:
	$(CARGO) test --workspace

## Rerun the VT throughput suite under lockf and fail if any metric regresses >5%.
bench:
	$(CARGO) bench --bench throughput --no-run
	lockf -k $(BENCH_LOCK) python3 scripts/bench-gate.py --cargo "$(CARGO)" --baseline $(BENCH_BASELINE)

## Capture a fresh bench/baseline.json under lockf (for kept optimization rounds).
bench-baseline:
	$(CARGO) bench --bench throughput --no-run
	lockf -k $(BENCH_LOCK) python3 scripts/bench-gate.py --cargo "$(CARGO)" --baseline $(BENCH_BASELINE) --update
