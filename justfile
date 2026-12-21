# Build tasks for Perseus on Windows. Run from Git Bash. `just shell` is the browser; the recipes without "shell" are
# for the gpui build and the bundle releases start from.
#
# CEF_PATH is where the CEF binaries live. cef-dll-sys downloads them (~300MB)
# there if they are missing. Set it yourself to use another CEF, such as the
# codec build from docs/codecs.md.

set positional-arguments

export CEF_PATH := env_var_or_default("CEF_PATH", env_var("USERPROFILE") / ".local/share/cef")

# Check that the prerequisites are in place
doctor:
    @command -v cmake >/dev/null && echo "cmake:  ok" || echo "cmake:  missing (winget install Kitware.CMake)"
    @command -v ninja >/dev/null && echo "ninja:  ok" || echo "ninja:  missing (winget install Ninja-build.Ninja)"
    @test -d vendor/zed && echo "gpui:   ok" || echo "gpui:   missing (bash scripts/vendor-gpui.sh)"

check:
    cargo check --workspace

build:
    cargo build -p orbit-browser

# Lay out target/bundle/Perseus: the executables beside CEF's files,
# without which the browser cannot start.
bundle:
    cargo run -p xtask

# The browser (shell/): built and started, without Chromium's sandbox
shell *args:
    cd shell && cargo run -- "$@"

# Its tests, the interface's too
shell-test:
    cd shell && cargo test --locked

# Bundle and launch the gpui build (app/), no longer released
run: bundle
    "target/bundle/Perseus/perseus.exe"

test:
    cargo test --workspace
    python -m unittest discover -s scripts -p 'test_*.py'

# A release-profile build in target/release-bundle/Perseus
release:
    cargo run -p xtask -- release

fmt:
    cargo fmt

clippy:
    cargo clippy --workspace --all-targets
