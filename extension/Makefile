BUILD ?= build
HOST ?= $(shell command -v tessera-browser-host)
NAME = dev.panzer.tessera
SOURCES = popup.html popup.js welcome.html welcome.js alone.js menu.html menu.js sheet.html sheet.js sheet.css early.js webauthn.js covered.js passkeys-content.js content.js background.js cards.js frame.js passkeys.js offscreen.html offscreen.js page.js common.js ui.js tessera.css icons _locales
FIREFOX_HOSTS = $(HOME)/.mozilla/native-messaging-hosts $(HOME)/.config/mozilla/native-messaging-hosts $(HOME)/.librewolf/native-messaging-hosts
CHROMIUM_HOSTS = $(HOME)/.config/BraveSoftware/Brave-Browser/NativeMessagingHosts $(HOME)/.config/chromium/NativeMessagingHosts $(HOME)/.config/google-chrome/NativeMessagingHosts

TESSERAD ?= $(abspath ../target/debug/tesserad)
CARGO ?= cargo
CARGO_BUILD_JOBS ?= 4

BROWSER ?= firefox
CHROMIUM ?= chromium

.PHONY: build xpi install-host check scenario browsers

build:
	@for browser in firefox chromium; do \
		mkdir -p "$(BUILD)/$$browser" && \
		cp -r $(addprefix browser/,$(SOURCES)) "$(BUILD)/$$browser/" && \
		cp "browser/manifest.$$browser.json" "$(BUILD)/$$browser/manifest.json" || exit 1; \
	done
	@echo "Firefox: $(BUILD)/firefox, Brave and Chromium: $(BUILD)/chromium"

xpi: build
	cd "$(BUILD)/firefox" && zip -qr -X ../tessera-firefox.xpi .

install-host:
	@case "$(HOST)" in /*) test -x "$(HOST)" ;; *) false ;; esac || { echo "HOST must be the full path of tessera-browser-host, for example: make install-host HOST=/usr/local/bin/tessera-browser-host" >&2; exit 1; }
	@for dir in $(FIREFOX_HOSTS); do \
		if [ -d "$$(dirname "$$dir")" ]; then mkdir -p "$$dir" && sed 's|@HOST@|$(HOST)|' host/firefox.json > "$$dir/$(NAME).json" && echo "written: $$dir/$(NAME).json"; else echo "skipped: $$dir (start that browser once, then run this again)"; fi; \
	done
	@for dir in $(CHROMIUM_HOSTS); do \
		if [ -d "$$(dirname "$$dir")" ]; then mkdir -p "$$dir" && sed 's|@HOST@|$(HOST)|' host/chromium.json > "$$dir/$(NAME).json" && echo "written: $$dir/$(NAME).json"; else echo "skipped: $$dir (start that browser once, then run this again)"; fi; \
	done

check: scenario
	python3 tests/tokens.py
	python3 tests/signed.py

tests/scenario/node_modules: tests/scenario/package-lock.json
	npm ci --prefix tests/scenario --ignore-scripts --no-audit --no-fund
	@touch $@

scenario: tests/scenario/node_modules
	@cd .. && CARGO_BUILD_JOBS=$(CARGO_BUILD_JOBS) $(CARGO) build --bin tesserad
	@TESSERAD=$(TESSERAD) CARGO_BUILD_JOBS=$(CARGO_BUILD_JOBS) $(CARGO) test -p tessera-browser-host scenario -- --ignored --nocapture

browsers: build
	@cd .. && CARGO_BUILD_JOBS=$(CARGO_BUILD_JOBS) $(CARGO) build --bin tesserad --bin tessera-browser-host
	@BROWSER=$(BROWSER) CHROMIUM=$(CHROMIUM) TESSERAD=$(TESSERAD) TESSERA_HOST=$(abspath ../target/debug/tessera-browser-host) EXTENSION=$(abspath $(BUILD))/$(BROWSER) node tests/scenario/live/run.js
