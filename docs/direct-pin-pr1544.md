# Direct-pin release correction

Backport of https://github.com/rmk-rs/rmk/pull/1544 (final upstream head `4043efbacba2dd78dcbd514b41b36961b848b31a`).

The scan loop keeps polling while a key is held or debounce is in progress. It waits for an active level only after a complete idle scan. The row following a resumed scan starts at column zero.

Compatibility adaptations for vendored RMK 0.9: keep the existing InputPin/Wait bounds and KeyState location, and keep the existing 100 us scan interval because this revision has no MATRIX_SCAN_INTERVAL_US constant. No host protocol or keymap changes.

This affects Madula physical direct-pin buttons in both topologies. The main branch is not changed by this backport on right-central.

## Validation

Run from the workspace root: `./just.sh rmk-madula all`.
The wrapper builds all 7 right-central and 8 normal-topology images into separate firmware/testing/Madula sets. Build output stays in the Rust-only rmk-madula profile.

`tests/direct_pin_regression.py` compiles the actual vendored scan implementation with host mocks for pins, time and the event type, removing only the input-device macro and replacing imports. It checks delayed releases in both polarities, release debounce, next-row scanning and idle wakeup. The same harness verifies that the unfixed 62840b8 baseline fails the delayed-release case. These tests do not simulate the BLE scheduler or prove hardware operation.

Hardware confirmation is still needed: hold and release each Madula physical button repeatedly during pointer activity, check that drag releases reliably, and test idle wakeup. No firmware has been flashed as part of this backport.
