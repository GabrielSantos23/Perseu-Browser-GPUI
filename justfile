# Tasks for Perseus on Windows. Run from Git Bash.
#
# CEF_PATH is where the CEF binaries live. cef-dll-sys downloads them (~300MB) there if they are missing.

set positional-arguments

export CEF_PATH := env_var_or_default("CEF_PATH", env_var("USERPROFILE") / ".local/share/cef")

# Check that the prerequisites are in place
doctor:
    @command -v cmake >/dev/null && echo "cmake:  ok" || echo "cmake:  missing (winget install Kitware.CMake)"
    @command -v ninja >/dev/null && echo "ninja:  ok" || echo "ninja:  missing (winget install Ninja-build.Ninja)"

# Build and start the browser, without Chromium's sandbox
run *args:
    cd shell && cargo run -- "$@"

# A built browser in a throwaway profile, to try a change in: open, log, drag, close
agent *args:
    python scripts/agent.py "$@"

# The browser's tests, the interface's too, and the scripts'
test:
    cd shell && cargo test --locked
    python -m unittest discover -s scripts -p 'test_*.py'
