# Shortcuts for local development and manual testing on macOS. Run `make` to list them.

APP := Local Dictation.app
INSTALLED := /Applications/$(APP)
BUNDLE_ID := io.github.mohdyawars.local-dictation
TOOLCHAIN := 1.100.1
LOG := dist/timing.log
# The brackets stop pkill from matching the shell that runs it.
PROCESS := [L]ocal Dictation.app/Contents/MacOS/local-dictation

.DEFAULT_GOAL := help
.PHONY: help setup install-pre-push check build install install-built run quit restart log status reset-permissions settings

help: ## List the targets
	@awk -F':.*## ' '/^[a-z-]+:.*## / {printf "  make %-18s %s\n", $$1, $$2}' $(MAKEFILE_LIST)

setup: ## Pin the CI toolchain
	rustup toolchain install $(TOOLCHAIN) --profile minimal --component rustfmt,clippy
	rustup override set $(TOOLCHAIN)

install-pre-push: ## Opt in to the pre-push hook without replacing an existing one
	@set -eu; \
		hook=$$(git rev-parse --git-path hooks/pre-push); \
		if [ -e "$$hook" ] || [ -L "$$hook" ]; then \
			printf 'Existing hook preserved: %s\n' "$$hook"; \
			exit 0; \
		fi; \
		mkdir -p "$$(dirname "$$hook")"; \
		(set -C; printf '%s\n' '#!/bin/sh' 'set -e' 'cargo fmt --check' \
			'cargo clippy --locked --all-targets -- -D warnings' 'cargo test --locked' \
			'if [ -d scripts/tests ]; then python3 -m unittest discover -s scripts/tests; fi' \
			> "$$hook"); \
		chmod +x "$$hook"

check: ## Format check, clippy and all tests
	cargo fmt --check
	cargo clippy --locked --all-targets -- -D warnings
	cargo test --locked
	@if [ -d scripts/tests ]; then python3 -m unittest discover -s scripts/tests; fi

build: ## Build the app and DMG into dist/
	./scripts/package-macos.sh

install: build install-built ## Build, then install

install-built: quit ## Install the app already in dist/ without rebuilding
	@test -d "dist/$(APP)" || { echo 'No app in dist/. Run make build first.'; exit 1; }
	rm -rf "$(INSTALLED)"
	ditto "dist/$(APP)" "$(INSTALLED)"

run: ## Open the installed app with timing output written to dist/timing.log
	mkdir -p dist
	open -n --env LOCAL_DICTATION_TIMING=1 --stderr "$(CURDIR)/$(LOG)" "$(INSTALLED)"

quit: ## Stop every running copy
	@pkill -f '$(PROCESS)' && sleep 1 || true

restart: quit run ## Quit and open again, for example after granting a permission

log: ## Follow the timing output
	@mkdir -p dist && touch $(LOG)
	tail -f $(LOG)

status: ## Show running copies and their CPU and memory use
	@pgrep -f '$(PROCESS)' | xargs -I{} ps -o pid,%cpu,rss,etime -p {} || true

reset-permissions: quit ## Forget the app's permissions, needed after a rebuild
	-tccutil reset ListenEvent $(BUNDLE_ID)
	-tccutil reset Accessibility $(BUNDLE_ID)
	-tccutil reset Microphone $(BUNDLE_ID)

settings: ## Open the Input Monitoring page in System Settings
	open "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent"
