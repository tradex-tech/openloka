# Contributing to OpenLoka

Thank you for your interest in contributing to **OpenLoka**, maintained by **Tradex CO., LTD. (躍創科技股份有限公司)**!

## Ways to Contribute

- **Bug reports & feature requests**: Open an issue describing your OS, CPU/GPU specs, OpenLoka version, and steps to reproduce.
- **Documentation & translations**: Improvements to `README.md`, `README.zh-TW.md`, `README.zh-CN.md`, `COMMERCIAL.md`, `TRADEMARK.md`, or `src/core/i18n/{en-US,zh-TW,zh-CN}.json` (keep all three locales in 100% key parity).
- **Code pull requests**: Focus each PR on a single clear change and ensure all checks below pass before submitting.

## Local Development & Verification

```bash
pnpm install

# Frontend checks
pnpm check:emoji
pnpm typecheck
pnpm test
pnpm build

# Rust workspace checks
cargo clippy --workspace -- -D warnings
cargo test --workspace

# Run desktop app in dev mode
pnpm tauri dev
```

### Architecture Boundaries

- `crates/openloka-core`: Pure domain logic, governance policy contracts (`commercial/`), and shared DTOs (`types/`) — zero I/O, zero network, zero Tauri/OS dependencies.
- `crates/openloka-runtime`: OS/hardware probes, 3-lane `ResourceGovernor`, pluggable governance & knowledge-source traits (`extensions/`), engine manager, hub/search/downloader, Axum gateway, SQLite store.
- `src-tauri`: Thin Tauri v2 IPC shell (`run_with_context_and_extensions`).
- `src`: Strict TypeScript (`no any`), Feature-Sliced structure, zero external CDN dependencies, full 3-locale i18n parity.

When modifying shared Rust DTOs in `crates/openloka-core/src/types/` or `crates/openloka-core/src/commercial/`, regenerate TypeScript bindings with:

```bash
cargo test -p openloka-core --features ts
```

## Contributor License Agreement (Dual-Licensing Notice)

OpenLoka is dual-licensed by **Tradex CO., LTD. (躍創科技股份有限公司)** under the **[GNU Affero General Public License v3.0 (`AGPL-3.0-only`)](LICENSE)** for the open-source Community Edition and under proprietary **Tradex Commercial Licenses** (Enterprise and OEM / White-Label editions — see **[COMMERCIAL.md](COMMERCIAL.md)**).

By submitting a pull request, patch, or other contribution to this repository, you agree to the following Contributor License Agreement (CLA):

1. You represent that the contribution is your original work and that you have the legal right to grant this license.
2. You grant **Tradex CO., LTD.** and recipients of software distributed by **Tradex CO., LTD.** a perpetual, worldwide, non-exclusive, transferable, royalty-free, irrevocable copyright and patent license to use, reproduce, modify, prepare derivative works of, publicly display, publicly perform, sublicense, and distribute your contribution and such derivative works under **both**:
   - the **GNU Affero General Public License v3.0 (`AGPL-3.0-only`)** (or any future open-source license adopted for the project), **and**
   - **proprietary / commercial licenses** (including closed-source Enterprise, OEM, and White-Label distributions) offered by **Tradex CO., LTD.**

For substantial external pull requests, maintainers may ask you to confirm acceptance of this CLA explicitly in the PR comment thread before merging.

## Questions & Commercial Inquiries

- Website: https://www.tradex-tech.com/
- Email: [service@tradex-tech.com](mailto:service@tradex-tech.com)
