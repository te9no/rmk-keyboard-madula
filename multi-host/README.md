# Madula Multi — experimental right central

Based on [RMK #1379](https://github.com/rmk-rs/rmk/pull/1379), merge
4a4c5b0d222da8d2aa83406230c58784a073673c. The four RMK crates in upstream/
are pinned to that revision with local Madula changes for split modules,
battery, pointing, Rynk, direct pins (#1544), radial reports and host switching.
The USB logger retains the local 1200-baud reset. The regular builds use
the original vendor tree. Build from the workspace with
`./just.sh rmk-madula multi-host` (Rust 1.99.0).

## Flash a matching set

Use multi-host-left.uf2 plus multi-host-right-MODE-rynk.uf2 and
multi-host-madula-MODE.uf2. Use the same MODE for both files:
tb, lpps, iqs or modules (runtime selection). Do not mix with other builds.
All three devices use separate settings at 0xC8000..0xD3FFF.
The module selection page is shared. Pair again after changing builds.
Rynk requires protocol 0.3. A 0.2-only editor cannot connect.

## Hardware checklist

1. Hold home-row Esc and tap Q to select profile 1. Pair the first host.
2. Hold Esc and tap W to select profile 2. Pair the second host.
3. Use Esc+Q/W to switch output while both hosts stay connected. Check
   for stuck keys, mouse buttons and dial actions on the previous host.
4. Esc+E changes USB/BLE preference. Check both halves, pointer, dial,
   battery and Rynk over USB. Hardware and editor checks are pending.

The two host links require extended advertising support. Only the selected
host receives input. Mock controller tests do not establish radio reliability.
