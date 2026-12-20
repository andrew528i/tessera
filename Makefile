FUZZ_DIR ?= $(HOME)/.local/share/tessera-fuzz
STOP ?=
SOAK_SECONDS ?= 3600
UI_WALK_SECONDS ?= 1800
SOAK_JOBS ?= 1
FUZZ_CPUS ?= 0-3
SOAK_KNOWN ?=

.PHONY: soak desktop-soak

soak: desktop-soak

desktop-soak:
	@SOAK_SECONDS=$(SOAK_SECONDS) UI_WALK_SECONDS=$(UI_WALK_SECONDS) STOP="$(STOP)" desktop/soak.sh
