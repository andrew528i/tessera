ROOT := $(abspath ..)
CARGO ?= cargo
CARGO_BUILD_JOBS ?= 4
TESSERAD ?= $(ROOT)/target/debug/tesserad
DESKTOP_BIN ?= $(CURDIR)/target/release/tessera-desktop
FIXTURE ?= $(ROOT)/core/tests/fixtures/backup.tessera
PYTHON ?= python3
QMLTESTRUNNER ?= qmltestrunner
WALK_SECONDS ?= 60
SEED ?= 0
ISOLATED := $(CURDIR)/isolated.sh

QT_ROOT ?= $(HOME)/Qt/6.11.3/macos

.PHONY: tesserad build test test-macos qml margins translations e2e walk soak

tesserad:
	@cd $(ROOT) && CARGO_BUILD_JOBS=$(CARGO_BUILD_JOBS) $(CARGO) build --bin tesserad

build:
	@CARGO_BUILD_JOBS=$(CARGO_BUILD_JOBS) $(CARGO) build --release --bin tessera-desktop

test: tesserad
	@TESSERAD=$(TESSERAD) TESSERA_ISOLATED_DISPLAY=offscreen $(ISOLATED) $(CARGO) test --bin tessera-desktop

test-macos: tesserad
	@QMAKE=$(QT_ROOT)/bin/qmake DYLD_FRAMEWORK_PATH=$(QT_ROOT)/lib QT_QPA_PLATFORM=offscreen TESSERAD=$(TESSERAD) TESSERA_ISOLATED=1 TESSERA_HOME=$(CURDIR)/target/test-home $(CARGO) test --bin tessera-desktop

qml:
	@TESSERA_ISOLATED_DISPLAY=offscreen QML_XHR_ALLOW_FILE_READ=1 QV4_GC_TIMELIMIT=0 $(ISOLATED) $(QMLTESTRUNNER) -input qml/tests

margins:
	@for language in en de ru ja; do \
		TESSERA_ISOLATED_DISPLAY=offscreen QT_QPA_PLATFORM=offscreen:configfile=qml/margins/screen.json QML_XHR_ALLOW_FILE_READ=1 QV4_GC_TIMELIMIT=0 $(ISOLATED) $(QMLTESTRUNNER) -input qml/margins -translation translations/$$language.qm || exit 1; \
	done

translations:
	@$(PYTHON) translations/check.py

e2e:
	@TESSERA_ISOLATED_DISPLAY=xvfb $(ISOLATED) $(PYTHON) -u tests/e2e.py $(DESKTOP_BIN) $(TESSERAD) $(FIXTURE)

walk:
	@TESSERA_ISOLATED_DISPLAY=xvfb $(ISOLATED) $(PYTHON) -u tests/walk.py $(DESKTOP_BIN) $(TESSERAD) $(FIXTURE) --seconds $(WALK_SECONDS) --seed $(SEED)

soak:
	@TESSERA_ISOLATED_DISPLAY=xvfb TESSERAD_BIN=$(TESSERAD) TESSERA_DESKTOP_BIN=$(DESKTOP_BIN) $(ISOLATED) ./soak.sh
