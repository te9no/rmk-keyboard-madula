//! Madula input-module selection: one firmware carries every module driver and
//! starts the one saved here at boot (the ZeroShift approach).
//!
//! The choice lives in its own flash page outside RMK storage, so the storage
//! schema (and every saved keymap) is untouched. The page sits between the end
//! of RMK storage in both topologies (0xE0000 / 0xF0000) and the Adafruit
//! bootloader (0xF4000). Old ZMK settings may have left data there; a record
//! is accepted only with its magic and inverted copy.
//!
//! Saving erases and writes the page with interrupts disabled and resets at
//! once, without re-enabling them: the radio may be mid-connection, and the
//! new module only takes effect after a reset anyway. The host sees the link
//! drop instead of a reply.
//!
//! Right central (`madula_module_remote`): the module sits on the Madula
//! peripheral. It reports [saved, active] when the split link comes up; the
//! central serves that over Rynk and relays a save, which the peripheral
//! applies by resetting itself. The central answers `RELAYED` and stays up.

use core::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

/// No module driver runs.
pub const NONE: u8 = 0;
/// PMW3610 trackball.
pub const TB: u8 = 1;
/// LPPS optical sensor.
pub const LPPS: u8 = 2;
/// IQS9151 trackpad.
pub const IQS: u8 = 3;
/// Highest valid module id.
pub const MAX: u8 = IQS;

/// Rynk command ids. Request range, above the upstream table (0x01xx..0x09xx),
/// so gui.rmk.rs never sends them and the upstream wire snapshots are unchanged.
pub const CMD_GET: u16 = 0x7D01;
pub const CMD_SET: u16 = 0x7D02;

const PAGE: u32 = 0x000F_3000;
const MAGIC: u32 = 0x314D_444D; // "MDM1"

static ACTIVE: AtomicU8 = AtomicU8::new(NONE);

/// `GetMadulaModule` response.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleState {
    /// Module saved in flash; applied at the next boot.
    pub saved: u8,
    /// Module whose driver this boot started.
    pub active: u8,
    /// Bit `n` set: module id `n` can be selected.
    pub supported: u8,
}

fn decode(words: [u32; 2]) -> u8 {
    let mode = (words[1] & 0xFF) as u8;
    let check = ((words[1] >> 8) & 0xFF) as u8;
    if words[0] == MAGIC && check == !mode && mode <= MAX { mode } else { NONE }
}

fn encode(mode: u8) -> [u32; 2] {
    [MAGIC, u32::from(mode) | (u32::from(!mode) << 8) | 0xFFFF_0000]
}

/// Module saved in flash, `NONE` without a valid record.
pub fn saved() -> u8 {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        // SAFETY: the page is inside the memory-mapped internal flash.
        let words = unsafe {
            [
                core::ptr::read_volatile(PAGE as *const u32),
                core::ptr::read_volatile((PAGE + 4) as *const u32),
            ]
        };
        decode(words)
    }
    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    NONE
}

/// Read the saved module once at boot and mark it active. Call before
/// starting a driver; start the driver this returns.
pub fn boot() -> u8 {
    let mode = saved();
    ACTIVE.store(mode, Ordering::Relaxed);
    mode
}

/// Module started by [`boot`].
pub fn active() -> u8 {
    ACTIVE.load(Ordering::Relaxed)
}

const SUPPORTED: u8 = (1 << NONE) | (1 << TB) | (1 << LPPS) | (1 << IQS);

/// `SetMadulaModule` reply when the save was handed to the Madula peripheral.
pub const RELAYED: u8 = 1;

pub enum RequestError {
    /// Not a module id.
    Invalid,
    /// Right central: the Madula peripheral is not connected.
    NotConnected,
}

/// Module state for `GetMadulaModule`; `None` until the peripheral reports.
#[cfg(not(feature = "madula_module_remote"))]
pub fn state() -> Option<ModuleState> {
    Some(ModuleState { saved: saved(), active: active(), supported: SUPPORTED })
}

/// Save `mode` here and reset. Returns only for an invalid id.
#[cfg(not(feature = "madula_module_remote"))]
pub fn request(mode: u8) -> Result<u8, RequestError> {
    if save_and_reset(mode) { Ok(0) } else { Err(RequestError::Invalid) }
}

#[cfg(feature = "madula_module_remote")]
mod remote {
    use core::sync::atomic::{AtomicU16, Ordering};

    use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
    use embassy_sync::signal::Signal;

    use super::*;

    const UNKNOWN: u16 = 0xFFFF;
    /// Peripheral's `saved << 8 | active`.
    static REMOTE: AtomicU16 = AtomicU16::new(UNKNOWN);
    /// Save request for the split driver to send to the Madula peripheral.
    pub static SET_REQUEST: Signal<CriticalSectionRawMutex, u8> = Signal::new();

    pub fn set_remote(saved: u8, active: u8) {
        REMOTE.store(u16::from(saved) << 8 | u16::from(active), Ordering::Relaxed);
    }

    pub fn clear_remote() {
        REMOTE.store(UNKNOWN, Ordering::Relaxed);
    }

    fn remote() -> Option<(u8, u8)> {
        let v = REMOTE.load(Ordering::Relaxed);
        (v != UNKNOWN).then_some(((v >> 8) as u8, v as u8))
    }

    pub fn state() -> Option<ModuleState> {
        remote().map(|(saved, active)| ModuleState { saved, active, supported: SUPPORTED })
    }

    pub fn request(mode: u8) -> Result<u8, RequestError> {
        if mode > MAX {
            return Err(RequestError::Invalid);
        }
        let (_, active) = remote().ok_or(RequestError::NotConnected)?;
        // Shown as saved until the peripheral resets and reports again.
        set_remote(mode, active);
        SET_REQUEST.signal(mode);
        Ok(RELAYED)
    }

    /// Pointing orientation for the module running on the peripheral:
    /// (invert_x, invert_y, swap_xy). PMW3610 mounting swaps axes only;
    /// LPPS reverses both signs.
    pub fn orientation() -> (bool, bool, bool) {
        match remote() {
            Some((_, TB)) => (false, false, true),
            Some((_, LPPS)) => (true, true, false),
            _ => (false, false, false),
        }
    }
}
#[cfg(feature = "madula_module_remote")]
pub use remote::*;

/// Write `mode` and reset. Returns only for an invalid id.
pub fn save_and_reset(mode: u8) -> bool {
    if mode > MAX {
        return false;
    }
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        const NVMC: u32 = 0x4001_E000;
        let ready = (NVMC + 0x400) as *const u32;
        let config = (NVMC + 0x504) as *mut u32;
        let erase_page = (NVMC + 0x508) as *mut u32;
        let wait = || while unsafe { core::ptr::read_volatile(ready) } & 1 == 0 {};
        cortex_m::interrupt::disable();
        // SAFETY: interrupts stay off until reset, so nothing else touches NVMC;
        // the page is outside the application image and RMK storage.
        unsafe {
            wait();
            core::ptr::write_volatile(config, 2); // erase enable
            core::ptr::write_volatile(erase_page, PAGE);
            wait();
            core::ptr::write_volatile(config, 1); // write enable
            for (i, word) in encode(mode).into_iter().enumerate() {
                core::ptr::write_volatile((PAGE + 4 * i as u32) as *mut u32, word);
                wait();
            }
            core::ptr::write_volatile(config, 0);
        }
        cortex_m::peripheral::SCB::sys_reset();
    }
    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    {
        ACTIVE.store(mode, Ordering::Relaxed);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_round_trips_every_module() {
        for mode in NONE..=MAX {
            assert_eq!(decode(encode(mode)), mode);
        }
    }

    #[test]
    fn erased_or_foreign_data_reads_as_none() {
        assert_eq!(decode([0xFFFF_FFFF; 2]), NONE);
        assert_eq!(decode([0; 2]), NONE);
        assert_eq!(decode([MAGIC, 0xFFFF_FF01]), NONE); // bad check byte
        assert_eq!(decode([MAGIC, 0xFFFF_FB04]), NONE); // id out of range
    }

    /// The ZeroShift settings page (te9no/zmk-feature-zeroshift, studio-web/rynk.mjs) reads the reply as
    /// [Ok tag, saved, active, supported] and sends Set as one raw byte.
    #[test]
    fn wire_layout_matches_the_settings_page() {
        use rmk_types::protocol::rynk::RynkError;
        let state = ModuleState { saved: IQS, active: TB, supported: 0x0F };
        let mut buf = [0u8; 8];
        let out = postcard::to_slice(&Ok::<ModuleState, RynkError>(state), &mut buf).unwrap();
        assert_eq!(out, &[0, IQS, TB, 0x0F]);
        let mut buf = [0u8; 4];
        assert_eq!(postcard::to_slice(&LPPS, &mut buf).unwrap(), &[LPPS]);
        assert!(CMD_GET & 0x8000 == 0 && CMD_SET & 0x8000 == 0, "request range");
    }

    #[test]
    fn rejects_unknown_id() {
        assert!(!save_and_reset(MAX + 1));
    }
}
