//! IQS9151 pointer, tap and two-finger scroll input.
//! Init sequence adapted from ShiniNet/zmk-driver-iqs9151 (MIT; see licenses).
use embassy_nrf::{bind_interrupts, gpio::Input, twim::{self, Twim}};
#[cfg(not(any(feature = "module-select", feature = "module-select-split")))]
use embassy_nrf::peripherals::TWISPI0;
// With every driver linked in, LPPS keeps TWISPI0 as SPIM; the trackpad takes TWISPI1.
#[cfg(any(feature = "module-select", feature = "module-select-split"))]
use embassy_nrf::peripherals::TWISPI1;
use embassy_time::{with_timeout, Duration, Instant, Timer};
use rmk::event::{publish_event, publish_event_async, KeyboardEvent, Axis, AxisEvent, AxisValType, PointingEvent};
use crate::iqs9151_config::*;
#[path = "iqs9151_gestures.rs"]
mod gestures;

#[cfg(madula_multi_host)]
type SensorBus = Twim<'static, embassy_nrf::mode::Async>;
#[cfg(not(madula_multi_host))]
type SensorBus = Twim<'static>;

#[cfg(not(any(feature = "module-select", feature = "module-select-split")))]
bind_interrupts!(pub struct Irqs { TWISPI0 => twim::InterruptHandler<TWISPI0>; });
#[cfg(any(feature = "module-select", feature = "module-select-split"))]
bind_interrupts!(pub struct Irqs { TWISPI1 => twim::InterruptHandler<TWISPI1>; });
#[derive(Debug)]
#[allow(dead_code)] // Payloads are retained for the CDC Debug formatter.
enum Error { ReadyTimeout, TransferTimeout, Bus(twim::Error), Product(u16), ResetTimeout, AtiTimeout, Reset }
struct Sensor { bus: SensorBus, ready: Input<'static> }
impl Sensor {
    async fn ready(&mut self) -> Result<(), Error> {
        // Default Force Comms Method=0 allows a bounded clock-stretched access
        // if firmware restarts while the sensor remains in event/low-power mode.
        let _ = with_timeout(Duration::from_millis(100), self.ready.wait_for_low()).await;
        Ok(())
    }
    async fn read(&mut self, reg: u16, data: &mut [u8]) -> Result<(), Error> {
        self.ready().await?;
        let result = with_timeout(Duration::from_millis(500), self.bus.write_read(0x56, &reg.to_le_bytes(), data))
            .await.map_err(|_| Error::TransferTimeout)?.map_err(Error::Bus);
        Timer::after_millis(1).await;
        result
    }
    async fn word(&mut self, reg: u16) -> Result<u16, Error> {
        let mut data = [0; 2]; self.read(reg, &mut data).await?;
        Ok(u16::from_le_bytes(data))
    }
    async fn write(&mut self, reg: u16, data: &[u8]) -> Result<(), Error> {
        for (index, chunk) in data.chunks(30).enumerate() {
            self.ready().await?;
            let mut tx = [0; 32];
            tx[..2].copy_from_slice(&(reg + (index * 30) as u16).to_le_bytes());
            tx[2..2 + chunk.len()].copy_from_slice(chunk);
            with_timeout(Duration::from_millis(500), self.bus.write(0x56, &tx[..2 + chunk.len()]))
                .await.map_err(|_| Error::TransferTimeout)?.map_err(Error::Bus)?;
            Timer::after_millis(1).await;
        }
        Ok(())
    }
    async fn set(&mut self, reg: u16, word: u16) -> Result<(), Error> {
        self.write(reg, &word.to_le_bytes()).await
    }
    async fn initialize(&mut self) -> Result<(), Error> {
        let id = self.word(0x1000).await?;
        log::info!("IQS9151 product=0x{:04x}", id);
        if id != 0x09bc { return Err(Error::Product(id)); }
        let ctrl = self.word(0x11bc).await?;
        self.set(0x11bc, ctrl | (1 << 9)).await?;
        let start = Instant::now();
        loop {
            if self.word(0x1020).await? & 0x80 != 0 { break; }
            if start.elapsed().as_millis() > 3000 { return Err(Error::ResetTimeout); }
            Timer::after_millis(10).await;
        }
        let ctrl = self.word(0x11bc).await?;
        self.set(0x11bc, ctrl | 0x80).await?;
        Timer::after_millis(100).await;
        log::info!("IQS9151 reset acknowledged");
        for (reg, data) in [(0x115c, ALP_COMPENSATION), (0x1178, MAIN_CONFIG),
                            (0x1218, RXTX_MAP), (0x1246, CHANNEL_DISABLE), (0x129e, SNAP_ENABLE)] {
            self.write(reg, data).await?;
        }
        // Same hardware rotation (270 degrees CCW) and tuning as Madula ZMK.
        let settings = self.word(0x11e2).await?;
        self.set(0x11e2, (settings & !7) | 5).await?;
        for (reg, val) in [(0x11e6,2457), (0x11e8,3072), (0x1196,400),
                           (0x11ea,30), (0x11ec,511), (0x11f6,0), (0x11f8,0)] {
            self.set(reg, val).await?;
        }
        // Bottom beta comes from the tuning keys (default 40; Madula ZMK uses 80) and can change at runtime.
        self.write(0x11ee, &[crate::iqs9151_tune::current().filter_beta]).await?;
        log::info!("IQS9151 configuration written; starting TP ATI");
        // TP is sensed in active mode. ALP is only sensed in low-power modes;
        // waiting for its queued request here can block an otherwise ready TP.
        self.set(0x11bc, 0x20).await?;
        let start = Instant::now();
        loop {
            let ctrl = self.word(0x11bc).await?;
            if ctrl & 0x20 == 0 { break; }
            if start.elapsed().as_millis() > 3000 {
                let info = self.word(0x1020).await?;
                log::warn!("IQS9151 ATI pending ctrl=0x{:04x} info=0x{:04x}", ctrl, info);
                return Err(Error::AtiTimeout);
            }
            Timer::after_millis(10).await;
        }
        // Keep streaming mode for bring-up: read one frame per RDY window.
        // Idle event-mode silence must not be treated as a failure.
        let settings = self.word(0x11be).await?;
        self.set(0x11be, settings & !0x100).await?;
        // Bulk defaults include SYSTEM_CONTROL=0. Acknowledge once after all
        // configuration writes, then verify; runtime resets still force reinit.
        self.set(0x11bc, 0x80).await?;
        let info = self.word(0x1020).await?;
        log::info!("IQS9151 post-init info=0x{:04x}", info);
        if info & 0x80 != 0 { return Err(Error::Reset); }
        log::info!("IQS9151 configured; tunable pointer; 1/2/3-finger tap; 2-finger scroll; 3-finger drag or swipe");
        Ok(())
    }
    async fn sample(&mut self) -> Result<gestures::Sample, Error> {
        let mut frame = [0; 40];
        self.read(0x1014, &mut frame).await?;
        gestures::decode(&frame).ok_or(Error::Reset)
    }
}

#[embassy_executor::task]
pub async fn run(bus: SensorBus, ready: Input<'static>) {
    let mut sensor = Sensor { bus, ready };
    Timer::after_secs(3).await;
    loop {
        if let Err(e) = sensor.initialize().await {
            log::warn!("IQS9151 init failed: {:?}; retry in 5s", e);
            Timer::after_secs(5).await; continue;
        }
        let mut report = Instant::now();
        let mut sum = [0i32; 2];
        let mut gestures = gestures::Gestures::default();
        let mut no_touch_bit = 0u32;
        let mut left_down = false;
        let mut beta = crate::iqs9151_tune::current().filter_beta;
        loop {
            match sensor.sample().await {
                Ok(sample) => {
                    let fingers = sample.fingers;
                    if fingers != 0 && !sample.touch { no_touch_bit += 1; }
                    let t = crate::iqs9151_tune::current();
                    if t.filter_beta != beta {
                        // Retry on the next sample if a transient write fails.
                        if let Err(e) = sensor.write(0x11ee, &[t.filter_beta]).await {
                            log::warn!("IQS9151 filter write failed: {:?}", e);
                        } else {
                            beta = t.filter_beta;
                            log::info!("IQS9151 filter beta={}", beta);
                        }
                    }
                    let params = gestures::Params { cursor_num: t.cursor_num, scroll_div: t.scroll_div,
                        tap_ms: t.tap_ms, tap_drag: t.tap_drag, lift_hold: t.lift_hold, three_drag: t.three_drag };
                    let now = Instant::now().as_millis();
                    let output = gestures.update(sample, now, params);
                    let [dx, dy] = output.pointer;
                    // Tap-drag and three-finger drag hold the left button (virtual column 3).
                    if let Some(pressed) = output.left {
                        log::info!("IQS9151 left={}", pressed);
                        publish_event_async(KeyboardEvent::key(if cfg!(feature = "right-central") { 0 } else { 4 }, 3, pressed)).await;
                        left_down = pressed;
                    }
                    if output.tap != 0 {
                        log::info!("IQS9151 tap fingers={}", output.tap);
                        tap_virtual(2 + output.tap).await;
                    }
                    if let Some(swipe) = output.swipe {
                        // Swipes are virtual columns 10..13 (up, down, left, right) so each
                        // direction can carry its own key in Vial (macOS and Windows differ). The
                        // defaults follow the macOS trackpad: swiping left shows the Space to the
                        // right (Ctrl+Right), up is Mission Control, down App Exposé.
                        log::info!("IQS9151 swipe {:?}", swipe);
                        tap_virtual(10 + swipe as u8).await;
                    }
                    for axis in 0..2 {
                        let value = output.scroll[axis];
                        // Preserve the existing Madula vertical scroll direction.
                        let col = if axis == 0 { if value < 0 {8} else {9} }
                                  else if value < 0 {6} else {7};
                        for _ in 0..value.unsigned_abs() { tap_virtual(col).await; }
                    }
                    if dx != 0 || dy != 0 {
                        publish_event(PointingEvent { device_id: 0, axes: [
                            AxisEvent { typ: AxisValType::Rel, axis: Axis::X, value: dx },
                            AxisEvent { typ: AxisValType::Rel, axis: Axis::Y, value: dy },
                            AxisEvent { typ: AxisValType::Rel, axis: Axis::Z, value: 0 },
                        ] });
                        sum[0] += i32::from(dx); sum[1] += i32::from(dy);
                    }
                    if report.elapsed().as_secs() >= 1 {
                        log::info!("IQS9151 fingers={} delta_sum={:?} bridged={} no_touch_bit={} gated={}",
                            fingers, sum, gestures.bridged, no_touch_bit, gestures.gated);
                        gestures.bridged = 0; no_touch_bit = 0; gestures.gated = 0;
                        sum = [0; 2]; report = Instant::now();
                    }
                }
                Err(e) => {
                    log::warn!("IQS9151 read failed: {:?}; output disabled", e);
                    // Re-init drops the gesture state; never leave a tap-drag button down.
                    if left_down { publish_event_async(KeyboardEvent::key(if cfg!(feature = "right-central") { 0 } else { 4 }, 3, false)).await; }
                    break;
                }
            }
            // Allow RDY deassertion after STOP and yield to BLE/USB tasks.
            Timer::after_millis(1).await;
        }
        Timer::after_secs(2).await;
    }
}


async fn tap_virtual(col: u8) {
    // Distinct virtual positions preserve physical Madula button bindings.
    // Await both events: never drop a release on a full event queue.
    publish_event_async(KeyboardEvent::key(if cfg!(feature = "right-central") { 0 } else { 4 }, col, true)).await;
    Timer::after_millis(8).await;
    publish_event_async(KeyboardEvent::key(if cfg!(feature = "right-central") { 0 } else { 4 }, col, false)).await;
}
