BIN := target/release
CARGO ?= cargo

.PHONY: all build debug test lint smoke install uninstall run screenshots clean

all: build

build:
	$(CARGO) build --release

debug:
	$(CARGO) build

test:
	$(CARGO) test --workspace

lint:
	$(CARGO) clippy --workspace --all-targets -- -D warnings
	$(CARGO) fmt --check

smoke: debug
	tests/ui-smoke.sh target/debug

install: build
	$(BIN)/zr-install install

uninstall:
	$(BIN)/zr-install uninstall

run: debug
	target/debug/zr-panel

screenshots: debug
	scripts/screenshots.sh

clean:
	$(CARGO) clean
