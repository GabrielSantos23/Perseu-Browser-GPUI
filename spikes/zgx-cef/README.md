# zgx + CEF spike (phase 0 of docs/zgx-migration-plan.md)

Needs a copy of zgx-desktop 0.2.1 with `zgx-desktop.patch` applied, in `vendor-zgx-desktop/` (not committed):

    cp -r ~/.cargo/registry/src/index.crates.io-*/zgx-desktop-0.2.1 vendor-zgx-desktop
    patch -p1 -d vendor-zgx-desktop < zgx-desktop.patch

Build with VS's ninja on PATH, run from the CEF folder (`shell/target/release/build`) with `ZGX_REDIRECT=1`.
`--auto-menu` opens the menu after 6 s; stderr has the `PROBE` / `SPIKE` lines.
