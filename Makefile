FUZZ_DIR ?= $(HOME)/.local/share/tessera-fuzz
STOP ?=
SOAK_SECONDS ?= 3600
FUZZ_SECONDS ?= 1800
UI_WALK_SECONDS ?= 1800
SOAK_JOBS ?= 1
FUZZ_CPUS ?= 0-3
SOAK_KNOWN ?=

.PHONY: soak fuzz-soak core-soak extension-soak desktop-soak

soak:
	@$(MAKE) --keep-going --no-print-directory fuzz-soak core-soak extension-soak desktop-soak

fuzz-soak:
	@TESSERA_FUZZ_DIR=$(FUZZ_DIR) SOAK_SECONDS=$(FUZZ_SECONDS) SOAK_JOBS=$(SOAK_JOBS) FUZZ_CPUS=$(FUZZ_CPUS) SOAK_KNOWN="$(SOAK_KNOWN)" core/fuzz/soak.py $(if $(STOP),--stop $(STOP),)

core-soak:
	@SOAK_SECONDS=$(SOAK_SECONDS) SOAK_DEADLINE=$(STOP) nix develop -c cargo test -p tessera-core --test scenario soak -- --ignored

extension-soak:
	@SOAK_SECONDS=$(SOAK_SECONDS) SCENARIO_SEED=$$(date +%s) nix develop -c $(MAKE) -C extension scenario

desktop-soak:
	@SOAK_SECONDS=$(SOAK_SECONDS) UI_WALK_SECONDS=$(UI_WALK_SECONDS) STOP="$(STOP)" desktop/soak.sh
