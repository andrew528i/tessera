PACKAGE := dev.panzer.tessera
APK := app/build/outputs/apk/full/release/app-full-release.apk
BUNDLE := app/build/outputs/bundle/playRelease/app-play-release.aab
DEBUG_APK := app/build/outputs/apk/full/debug/app-full-debug.apk
TEST_APK := app/build/outputs/apk/androidTest/full/debug/app-full-debug-androidTest.apk
TEST_PACKAGE := $(PACKAGE).debug.test
RUST := $(abspath $(CURDIR)/..)
STAGE := $(CURDIR)/build/rust
SIGNING := $(CURDIR)/signing
KEYSTORE := $(SIGNING)/release.keystore
PASSWORD := $(SIGNING)/release.password
UPLOAD_KEYSTORE := $(SIGNING)/upload.keystore
UPLOAD_PASSWORD := $(SIGNING)/upload.password
CACHE := .cache
PHONE_CACHE := $(CACHE)/phone
EMULATOR_API ?= 37.0
SHARDS ?= 1
SHARD_INDEX ?= 0
RUN_SHARDS := $(if $(TEST),1,$(SHARDS))
AVD := tessera$(if $(filter 37.0,$(EMULATOR_API)),,-$(EMULATOR_API))
EMULATOR_NAME := emulator$(if $(filter 37.0,$(EMULATOR_API)),,-$(EMULATOR_API))
EMULATOR_CACHE := $(CACHE)/$(if $(filter 1,$(RUN_SHARDS)),$(EMULATOR_NAME),$(EMULATOR_NAME)-$(SHARD_INDEX))
EMULATOR ?= $(shell cat $(EMULATOR_CACHE) 2>/dev/null)
TEST_TIMEOUT ?= 2700
FAKE_NETWORK := .
FRESH_TESTS := dev.panzer.tessera.StartFlowTest,dev.panzer.tessera.BackupFlowTest,dev.panzer.tessera.OnboardingImportTest,dev.panzer.tessera.UiAuditShotsTest,dev.panzer.tessera.ListGapTest,dev.panzer.tessera.HiddenSpaceTest,dev.panzer.tessera.HiddenChipTest,dev.panzer.tessera.Wave5LShotsTest,dev.panzer.tessera.WebsiteIconRecentTest,dev.panzer.tessera.PairingFlowTest
ABIS ?= $(if $(filter-out test check verify,$(MAKECMDGOALS)),arm64-v8a x86_64,$(if $(filter check verify,$(MAKECMDGOALS)),x86_64))
TEST_ARGS ?= $(if $(TEST),-e class $(subst $(eval) ,$(comma),$(addprefix dev.panzer.tessera.,$(subst $(comma), ,$(TEST)))))
comma := ,
export ANDROID_ADB_SERVER_PORT ?= 5039
RUN := $(if $(ANDROID_HOME),,nix develop $(CURDIR) --command)
FIREBASE := $(CURDIR)/google-services.json
GRADLE = $(RUN) gradle --quiet -Ptessera.keystore=$(KEYSTORE) -Ptessera.keystorePassword="$$(cat $(PASSWORD))" -Ptessera.uploadKeystore=$(UPLOAD_KEYSTORE) -Ptessera.uploadKeystorePassword="$$(cat $(UPLOAD_PASSWORD))" -Ptessera.firebase=$(FIREBASE)
DEVICE := device=$$(cat $(PHONE_CACHE)); trap "adb disconnect $$device >/dev/null 2>&1 || true" EXIT

.PHONY: help rust build test check verify install logs phone emulator emulators clean

help:
	@printf '%s\n' \
	  'make rust       build the Rust core for arm64 and x86_64 and generate its Kotlin bindings' \
	  'make build      build the signed APK with SMS codes and the Play bundle without them' \
	  'make test       run the unit tests' \
	  'make check      run the device tests on this worktree emulator, EMULATOR= or the cached serial' \
	  '                TEST=VaultFlowTest or TEST=VaultFlowTest,QuickFlowTest#opensTheSheet runs only those' \
	  '                SHARDS=2 splits the suite over two emulators in parallel' \
	  'make verify     run the unit tests and the device tests' \
	  'make install    build and install it on the phone' \
	  'make logs       follow the app log on the phone' \
	  'make phone      find the phone over USB or Wi-Fi debugging and remember it' \
	  'make emulator   start an Android 17 emulator for this worktree on a free port, or Android 13 with EMULATOR_API=33' \
	  '                SHARDS=2 starts one emulator per shard, recorded in $(CACHE)/$(EMULATOR_NAME)-N' \
	  'make clean      remove build outputs' \
	  '' \
	  'PHONE=<ip> sets the phone address once, it is cached in $(PHONE_CACHE)'

rust:
	@$(RUN) bash -euo pipefail -c ' \
	  cd $(RUST); \
	  $(if $(ABIS),cargo ndk $(addprefix -t ,$(ABIS)) -o $(STAGE)/jniLibs build --release -p tessera-ffi --quiet;) \
	  cargo build --release -p tessera-ffi --quiet; \
	  rm -rf $(STAGE)/kotlin; \
	  cargo run --release -p tessera-ffi --bin uniffi-bindgen --quiet -- generate \
	    --library target/release/libtessera.so --language kotlin --no-format --out-dir $(STAGE)/kotlin >/dev/null'

build: $(KEYSTORE) $(UPLOAD_KEYSTORE) rust
	@$(GRADLE) :app:assembleFullRelease :app:bundlePlayRelease

test: $(KEYSTORE) $(UPLOAD_KEYSTORE) rust
	@$(GRADLE) :app:testFullDebugUnitTest :app:testPlayDebugUnitTest

soak: $(KEYSTORE) $(UPLOAD_KEYSTORE) rust
	@$(GRADLE) $(if $(SOAK_SECONDS),-Ptessera.soakSeconds=$(SOAK_SECONDS)) $(if $(SOAK_DEADLINE),-Ptessera.soakDeadline=$(SOAK_DEADLINE)) :app:testFullDebugUnitTest --rerun-tasks --tests dev.panzer.tessera.ScenarioControlTest.controlSoak

check: $(KEYSTORE) $(UPLOAD_KEYSTORE) rust
	@$(GRADLE) :app:assembleFullDebug :app:assembleFullDebugAndroidTest
	@if [ "$(RUN_SHARDS)" != 1 ]; then $(MAKE) --no-print-directory emulators; fi
	@$(RUN) bash -euo pipefail -c ' \
	  if [ "$(RUN_SHARDS)" = 1 ]; then \
	  if [ -z "$(EMULATOR)" ]; then printf "No emulator is recorded for this worktree, run make emulator first\n" >&2; exit 1; fi; \
	  adb devices | grep -q "^$(EMULATOR)[[:space:]]" || { printf "Emulator $(EMULATOR) is not running, run make emulator first\n" >&2; exit 1; }; \
	  export STAND_PORT=$$(python3 -c "import socket,sys; s=socket.socket(); s.bind((sys.argv[1],0)); print(s.getsockname()[1]); s.close()" 127.0.0.1); \
	  cd $(RUST) && cargo build --release --quiet -p tessera-daemon -p tessera-cli; \
	  stand=$$(mktemp -d -t tessera-stand.XXXXXX); trap "kill \$$(cat $$stand/hub.pid) 2>/dev/null || true; rm -rf $$stand; adb -s $(EMULATOR) shell cmd wifi reset-fake-scans >/dev/null 2>&1 || true; adb -s $(EMULATOR) unroot >/dev/null 2>&1 || true" EXIT; \
	  $(CURDIR)/stand.sh $$stand $(RUST)/target/release; \
	  cd $(CURDIR); \
	  adb -s $(EMULATOR) install -r $(DEBUG_APK) >/dev/null; \
	  adb -s $(EMULATOR) install -r $(TEST_APK) >/dev/null; \
	  fresh() { \
	    adb -s $(EMULATOR) shell pm clear $(PACKAGE).debug >/dev/null; \
	    for _ in $$(seq 50); do adb -s $(EMULATOR) shell dumpsys activity recents | grep -q "A=[0-9]*:$(PACKAGE).debug}" || break; sleep 0.2; done; \
	    if adb -s $(EMULATOR) shell pm list permissions -g | grep -q "android.permission.ACCESS_LOCAL_NETWORK"; then \
	      adb -s $(EMULATOR) shell pm grant $(PACKAGE).debug android.permission.ACCESS_LOCAL_NETWORK; \
	    fi; \
	  }; \
	  fresh; \
	  for _ in $$(seq 120); do adb -s $(EMULATOR) shell cmd wifi status 2>/dev/null | grep -q "Wifi is connected" && break; adb -s $(EMULATOR) shell cmd wifi set-wifi-enabled enabled >/dev/null 2>&1 || true; adb -s $(EMULATOR) shell cmd wifi connect-network AndroidWifi open >/dev/null 2>&1 || true; sleep 0.5; done; \
	  q=$$(printf "\047"); fake=""; \
	  if adb -s $(EMULATOR) root 2>/dev/null | grep -qv "cannot"; then \
	    adb -s $(EMULATOR) wait-for-device; \
	    adb -s $(EMULATOR) shell "cmd wifi add-fake-scan $(FAKE_NETWORK) 80:01:02:03:04:05 $${q}[WPA2-PSK-CCMP][RSN-PSK-CCMP][ESS]$$q 2437 -40 && cmd wifi start-faking-scans" >/dev/null && fake="-e fakeNetwork $(FAKE_NETWORK)"; \
	  fi; \
	  timeout_seconds=$${TEST_TIMEOUT:-$(TEST_TIMEOUT)}; \
	  run() { $(CURDIR)/stand.sh $$stand $(RUST)/target/release links; timeout --foreground $$timeout_seconds adb -s $(EMULATOR) shell "am instrument -w -e link $$q$$(cat $$stand/link)$$q -e link2 $$q$$(cat $$stand/link2)$$q -e password $${q}correct horse battery$$q $$fake $$* $(TEST_PACKAGE)/androidx.test.runner.AndroidJUnitRunner"; }; \
	  timed_out() { printf "The run %s timed out after %s seconds\n" "$$1" "$$timeout_seconds" >&2; failed=1; }; \
	  failed=""; code=0; \
	  if [ -n "$(TEST_ARGS)" ]; then \
	    result=$$(run $(TEST_ARGS)) || code=$$?; \
	    if [ "$$code" = 124 ]; then timed_out "$(TEST_ARGS)"; fi; \
	  else \
	    result=$$(run -e fresh 1 -e class $(FRESH_TESTS)) || code=$$?; \
	    if [ "$$code" = 124 ]; then timed_out "$(FRESH_TESTS)"; else \
	      fresh; \
	      code=0; second=$$(run -e notClass $(FRESH_TESTS)) || code=$$?; \
	      if [ "$$code" = 124 ]; then timed_out "the rest of the suite"; fi; \
	      printf -v result "%s\n%s" "$$result" "$$second"; \
	    fi; \
	  fi; \
	  printf "%s\n" "$$result"; \
	  if [ -n "$$failed" ]; then exit 1; fi; \
	  ! grep -qE "FAILURES!!!|INSTRUMENTATION_FAILED|Process crashed" <<< "$$result"; \
	  else \
	    shards="$(SHARDS)"; \
	    case "$$shards" in ""|*[!0-9]*|0) printf "SHARDS must be a positive integer\n" >&2; exit 1;; esac; \
	    work=$$(mktemp -d -t tessera-check.XXXXXX); \
	    stands=(); serials=(); fakes=(); ports=(); \
	    cleanup() { \
	      for stand in "$${stands[@]}"; do \
	        if [ -n "$$stand" ]; then \
	          if [ -f "$$stand/hub.pid" ]; then kill "$$(cat "$$stand/hub.pid")" 2>/dev/null || true; fi; \
	          rm -rf "$$stand"; \
	        fi; \
	      done; \
	      for serial in "$${serials[@]}"; do \
	        if [ -n "$$serial" ]; then \
	          adb -s "$$serial" shell cmd wifi reset-fake-scans >/dev/null 2>&1 || true; \
	          adb -s "$$serial" unroot >/dev/null 2>&1 || true; \
	        fi; \
	      done; \
	      rm -rf "$$work"; \
	    }; \
	    trap cleanup EXIT; \
	    cd $(RUST) && cargo build --release --quiet -p tessera-daemon -p tessera-cli; \
	    for i in $$(seq 0 $$((shards-1))); do \
	      cache_file=$(CURDIR)/$(CACHE)/$(EMULATOR_NAME)-$$i; \
	      serial=$$(cat "$$cache_file" 2>/dev/null || true); \
	      if [ -z "$$serial" ]; then printf "No emulator is recorded for shard %s, run make emulator SHARDS=%s first\n" "$$i" "$$shards" >&2; exit 1; fi; \
	      adb devices | grep -q "^$$serial[[:space:]]" || { printf "Emulator %s for shard %s is not running, run make emulator SHARDS=%s first\n" "$$serial" "$$i" "$$shards" >&2; exit 1; }; \
	      serials+=("$$serial"); \
	    done; \
	    cd $(CURDIR); \
	    for i in $$(seq 0 $$((shards-1))); do \
	      stand=$$(mktemp -d -t tessera-stand.XXXXXX); \
	      stands+=("$$stand"); \
	      port=$$(python3 -c "import socket,sys; s=socket.socket(); s.bind((sys.argv[1],0)); print(s.getsockname()[1]); s.close()" 127.0.0.1); \
	      ports+=("$$port"); \
	      STAND_PORT=$$port $(CURDIR)/stand.sh "$$stand" $(RUST)/target/release; \
	    done; \
	    q=$$(printf "\047"); \
	    fresh_on() { \
	      serial="$$1"; \
	      adb -s "$$serial" shell pm clear $(PACKAGE).debug >/dev/null; \
	      for _ in $$(seq 50); do adb -s "$$serial" shell dumpsys activity recents | grep -q "A=[0-9]*:$(PACKAGE).debug}" || break; sleep 0.2; done; \
	      if adb -s "$$serial" shell pm list permissions -g | grep -q "android.permission.ACCESS_LOCAL_NETWORK"; then \
	        adb -s "$$serial" shell pm grant $(PACKAGE).debug android.permission.ACCESS_LOCAL_NETWORK; \
	      fi; \
	    }; \
	    for i in $$(seq 0 $$((shards-1))); do \
	      serial="$${serials[$$i]}"; \
	      adb -s "$$serial" install -r $(DEBUG_APK) >/dev/null; \
	      adb -s "$$serial" install -r $(TEST_APK) >/dev/null; \
	      fresh_on "$$serial"; \
	      for _ in $$(seq 120); do adb -s "$$serial" shell cmd wifi status 2>/dev/null | grep -q "Wifi is connected" && break; adb -s "$$serial" shell cmd wifi set-wifi-enabled enabled >/dev/null 2>&1 || true; adb -s "$$serial" shell cmd wifi connect-network AndroidWifi open >/dev/null 2>&1 || true; sleep 0.5; done; \
	      fake=""; \
	      if adb -s "$$serial" root 2>/dev/null | grep -qv "cannot"; then \
	        adb -s "$$serial" wait-for-device; \
	        adb -s "$$serial" shell "cmd wifi add-fake-scan $(FAKE_NETWORK) 80:01:02:03:04:05 $${q}[WPA2-PSK-CCMP][RSN-PSK-CCMP][ESS]$${q} 2437 -40 && cmd wifi start-faking-scans" >/dev/null && fake="-e fakeNetwork $(FAKE_NETWORK)"; \
	      fi; \
	      fakes+=("$$fake"); \
	    done; \
	    timeout_seconds=$${TEST_TIMEOUT:-$(TEST_TIMEOUT)}; \
	    run_for() { \
	      i="$$1"; shift; \
	      serial="$${serials[$$i]}"; stand="$${stands[$$i]}"; \
	      STAND_PORT="$${ports[$$i]}" $(CURDIR)/stand.sh "$$stand" $(RUST)/target/release links; \
	      timeout --foreground "$$timeout_seconds" adb -s "$$serial" shell "am instrument -w -e link $$q$$(cat "$$stand/link")$$q -e link2 $$q$$(cat "$$stand/link2")$$q -e password $${q}correct horse battery$${q} $${fakes[$$i]} $$* $(TEST_PACKAGE)/androidx.test.runner.AndroidJUnitRunner"; \
	    }; \
	    timed_out() { printf "The run %s timed out after %s seconds\n" "$$1" "$$timeout_seconds" >&2; failed=1; }; \
	    failed=""; \
	    fresh_code=0; \
	    run_for 0 -e fresh 1 -e class $(FRESH_TESTS) >"$$work/fresh.out" 2>&1 || fresh_code=$$?; \
	    if [ "$$fresh_code" = 124 ]; then timed_out "$(FRESH_TESTS)"; fi; \
	    if [ "$$fresh_code" != 0 ] && [ "$$fresh_code" != 124 ]; then failed=1; fi; \
	    if [ "$$fresh_code" != 124 ]; then \
	      fresh_on "$${serials[0]}"; \
	      for i in $$(seq 0 $$((shards-1))); do \
	        ( code=0; run_for "$$i" -e numShards "$$shards" -e shardIndex "$$i" -e notClass $(FRESH_TESTS) >"$$work/rest-$$i.out" 2>&1 || code=$$?; printf "%s\n" "$$code" >"$$work/rest-$$i.code" ) & \
	      done; \
	      wait; \
	    fi; \
	    count_tests() { \
	      n=$$(sed -nE "s/.*OK [(]([0-9]+) tests?[)].*/\1/p; s/.*Tests run: ([0-9]+),.*/\1/p" "$$1" 2>/dev/null | tail -1); \
	      printf "%s\n" "$${n:-0}"; \
	    }; \
	    fresh_count=$$(count_tests "$$work/fresh.out"); \
	    total=$$fresh_count; \
	    printf "Fresh tests: %s\n" "$$fresh_count"; \
	    if grep -qE "FAILURES!!!|INSTRUMENTATION_FAILED|Process crashed" "$$work/fresh.out"; then failed=1; fi; \
	    for i in $$(seq 0 $$((shards-1))); do \
	      file="$$work/rest-$$i.out"; \
	      if [ -f "$$file" ]; then \
	        n=$$(count_tests "$$file"); \
	        total=$$((total+n)); \
	        printf "Shard %s: %s tests\n" "$$i" "$$n"; \
	        code=$$(cat "$$work/rest-$$i.code" 2>/dev/null || printf 1); \
	        if [ "$$code" = 124 ]; then timed_out "shard $$i"; \
	        elif [ "$$code" != 0 ]; then failed=1; fi; \
	        if grep -qE "FAILURES!!!|INSTRUMENTATION_FAILED|Process crashed" "$$file"; then failed=1; fi; \
	      fi; \
	    done; \
	    printf "Total tests: %s\n" "$$total"; \
	    if [ -f "$$work/fresh.out" ]; then \
	      grep -E "^[0-9]+[)] |^INSTRUMENTATION_FAILED:|^shortMsg=|Process crashed" "$$work/fresh.out" | sed "s/^/  [fresh] /" || true; \
	    fi; \
	    for i in $$(seq 0 $$((shards-1))); do \
	      file="$$work/rest-$$i.out"; \
	      if [ -f "$$file" ]; then \
	        grep -E "^[0-9]+[)] |^INSTRUMENTATION_FAILED:|^shortMsg=|Process crashed" "$$file" | sed "s/^/  [shard $$i] /" || true; \
	      fi; \
	    done; \
	    if [ -n "$$failed" ]; then exit 1; fi; \
	    exit 0; \
	  fi'

verify: test check

install: build phone
	@$(RUN) bash -euo pipefail -c '$(DEVICE); adb -s "$$device" install -r $(APK)'

logs: phone
	@$(RUN) bash -c '$(DEVICE); adb -s "$$device" logcat --pid="$$(adb -s "$$device" shell pidof $(PACKAGE))"'

phone:
	@mkdir -p $(CACHE)
	@$(RUN) bash -euo pipefail -c ' \
	  cached=$$(cat $(PHONE_CACHE) 2>/dev/null || true); \
	  if [ -z "$(PHONE)" ] && [ -n "$$cached" ] && [ "$$(adb -s "$$cached" get-state 2>/dev/null)" = device ]; then exit 0; fi; \
	  attached=$$(adb devices | awk "NR > 1 && \$$2 == \"device\" && \$$1 !~ /^emulator-/ { print \$$1; exit }"); \
	  if [ -z "$(PHONE)" ] && [ -n "$$attached" ]; then printf "%s\n" "$$attached" > $(PHONE_CACHE); exit 0; fi; \
	  announced=$$(avahi-browse -rtp _adb-tls-connect._tcp 2>/dev/null | awk -F";" "\$$1 == \"=\" && \$$8 ~ /^[0-9.]+$$/ { print \$$8 \":\" \$$9; exit }"); \
	  if [ -z "$(PHONE)" ] && [ -n "$$announced" ] && adb connect "$$announced" | grep -q "connected to"; then \
	    printf "%s\n" "$$announced" > $(PHONE_CACHE); printf "Connected to %s\n" "$$announced"; exit 0; \
	  fi; \
	  address="$(PHONE)"; \
	  if [ -z "$$address" ]; then address=$${cached%:*}; fi; \
	  if [ -z "$$address" ]; then \
	    printf "No phone found. Turn on Wireless debugging and run make phone PHONE=<ip>\n" >&2; exit 1; \
	  fi; \
	  printf "Looking for the wireless debugging port on %s\n" "$$address"; \
	  for port in $$(nmap -Pn -T4 --open -p 30000-49999 "$$address" | awk -F/ "/^[0-9]+\/tcp/ { print \$$1 }"); do \
	    if adb connect "$$address:$$port" | grep -q "connected to"; then \
	      printf "%s\n" "$$address:$$port" > $(PHONE_CACHE); \
	      printf "Connected to %s\n" "$$address:$$port"; exit 0; \
	    fi; \
	  done; \
	  printf "Wireless debugging is not listening on %s\n" "$$address" >&2; exit 1'

emulators:
	@missing=""; \
	for i in $$(seq 0 $$(($(SHARDS)-1))); do \
	  if [ "$(SHARDS)" = 1 ]; then file=$(CACHE)/$(EMULATOR_NAME); else file=$(CACHE)/$(EMULATOR_NAME)-$$i; fi; \
	  serial=$$(cat $$file 2>/dev/null || true); \
	  if [ -n "$$serial" ] && $(RUN) adb -s "$$serial" get-state 2>/dev/null | grep -q '^device$$'; then continue; fi; \
	  missing="$$missing $$i"; \
	done; \
	if [ -n "$$missing" ]; then $(MAKE) --no-print-directory emulator SHARDS=$(SHARDS) EMULATOR_FLAGS="$(EMULATOR_FLAGS) -no-window" EMULATOR_ONLY="$$missing"; fi

emulator:
	@$(RUN) bash -euo pipefail -c ' \
	  avd=$$HOME/.android/avd; \
	  mkdir -p $$avd/$(AVD).avd; \
	  printf "%s\n" "path=$$avd/$(AVD).avd" "target=android-$(EMULATOR_API)" > $$avd/$(AVD).ini; \
	  printf "%s\n" \
	    "image.sysdir.1=$$ANDROID_HOME/system-images/android-$(EMULATOR_API)/google_apis/x86_64/" \
	    "abi.type=x86_64" "hw.cpu.arch=x86_64" "hw.cpu.ncore=4" "hw.ramSize=4096" \
	    "hw.lcd.width=1344" "hw.lcd.height=2992" "hw.lcd.density=480" \
	    "hw.keyboard=yes" "hw.camera.back=emulated" "disk.dataPartition.size=4G" \
	    > $$avd/$(AVD).avd/config.ini; \
	  mkdir -p $(CACHE); \
	  indices="$(EMULATOR_ONLY)"; \
	  if [ -z "$$indices" ]; then indices=$$(seq 0 $$(($(SHARDS)-1))); fi; \
	  cache_for() { if [ "$(SHARDS)" = 1 ]; then printf "%s\n" "$(CACHE)/$(EMULATOR_NAME)"; else printf "%s\n" "$(CACHE)/$(EMULATOR_NAME)-$$1"; fi; }; \
	  taken=""; \
	  for i in $$indices; do \
	    port=""; \
	    for candidate in $$(seq 5554 2 5584 | shuf); do \
	      case " $$taken " in *" $$candidate "*) continue;; esac; \
	      if python3 -c "import socket,sys; s=socket.socket(); s.bind((sys.argv[1],int(sys.argv[2]))); t=socket.socket(); t.bind((sys.argv[1],int(sys.argv[2])+1)); s.close(); t.close()" 127.0.0.1 $$candidate 2>/dev/null; then port=$$candidate; taken="$$taken $$candidate"; break; fi; \
	    done; \
	    if [ -z "$$port" ]; then printf "No free emulator port between 5554 and 5584\n" >&2; exit 1; fi; \
	    serial=emulator-$$port; \
	    file=$$(cache_for $$i); \
	    printf "%s\n" $$serial > $$file; \
	    nohup nice -n 19 emulator -avd $(AVD) -port $$port -read-only -no-snapshot -no-boot-anim -gpu swiftshader_indirect $(EMULATOR_FLAGS) >$(CACHE)/$$serial.log 2>&1 </dev/null & \
	    printf "Started %s with $(AVD), recorded in %s\n" $$serial $$file; \
	  done; \
	  for i in $$indices; do \
	    file=$$(cache_for $$i); serial=$$(cat $$file); \
	    booted=""; \
	    for _ in $$(seq 300); do if adb -s $$serial shell getprop sys.boot_completed 2>/dev/null | grep -q 1; then booted=1; break; fi; sleep 1; done; \
	    if [ -z "$$booted" ]; then printf "%s did not finish booting, see $(CACHE)/%s.log\n" $$serial $$serial >&2; exit 1; fi; \
	    for _ in $$(seq 120); do adb -s $$serial shell cmd wifi status 2>/dev/null | grep -q "Wifi is connected" && break; adb -s $$serial shell cmd wifi set-wifi-enabled enabled >/dev/null 2>&1 || true; adb -s $$serial shell cmd wifi connect-network AndroidWifi open >/dev/null 2>&1 || true; sleep 0.5; done; \
	  done'

clean:
	@rm -rf build
	@$(RUN) gradle --quiet clean

$(KEYSTORE):
	@mkdir -p $(SIGNING)
	@umask 077 && head -c 24 /dev/urandom | base64 > $(PASSWORD)
	@umask 077 && $(RUN) keytool -genkeypair -keystore $@ -alias tessera -keyalg EC -groupname secp256r1 \
	  -validity 36500 -dname "CN=Tessera" -storepass "$$(cat $(PASSWORD))" -keypass "$$(cat $(PASSWORD))" >/dev/null
	@chmod 600 $@

$(UPLOAD_KEYSTORE):
	@mkdir -p $(SIGNING)
	@umask 077 && head -c 24 /dev/urandom | base64 > $(UPLOAD_PASSWORD)
	@umask 077 && $(RUN) keytool -genkeypair -keystore $@ -alias tessera -keyalg RSA -keysize 4096 \
	  -validity 36500 -dname "CN=Tessera" -storepass "$$(cat $(UPLOAD_PASSWORD))" -keypass "$$(cat $(UPLOAD_PASSWORD))" >/dev/null
	@chmod 600 $@
