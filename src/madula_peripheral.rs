#![no_main]
#![no_std]
use rmk::macros::rmk_peripheral;
#[cfg(any(feature = "pmw3610", feature = "module-select-split"))]
mod pmw3610;
#[cfg(any(feature = "lpps", feature = "module-select-split"))]
mod lpps;
#[cfg(any(feature = "iqs9151", feature = "module-select-split"))]
mod iqs9151;
#[cfg(any(feature = "iqs9151", feature = "module-select-split"))]
mod iqs9151_config;
#[cfg(any(feature = "iqs9151", feature = "module-select-split"))]
mod iqs9151_tune;
#[cfg(not(any(feature = "pmw3610", feature = "lpps", feature = "iqs9151", feature = "module-select-split")))]
compile_error!("Select a Madula input module");
#[cfg(all(feature = "module-select-split", any(feature = "pmw3610", feature = "lpps", feature = "iqs9151")))]
compile_error!("module-select-split links every module driver; do not also pick one");
mod battery_audit;
mod status_led;
#[rmk_peripheral(id = 1)]
mod keyboard_peripheral {
    #[Override(usb)]
    fn init_usb() {
        #[cfg(any(feature = "iqs9151", feature = "module-select-split"))]
        spawner.spawn(crate::iqs9151_tune::receive_split().unwrap());
        // Only the saved module's driver starts; the right half learns which over the split link.
        #[cfg(feature = "module-select-split")]
        match rmk::madula_module::boot() {
            rmk::madula_module::TB => {
                use embassy_nrf::gpio::{Output, Input, Flex, Level, OutputDrive, Pull};
                spawner.spawn(crate::pmw3610::run(
                    Output::new(p.P1_13, Level::High, OutputDrive::Standard),
                    Flex::new(p.P1_15),
                    Output::new(p.P1_12, Level::High, OutputDrive::Standard),
                    Input::new(p.P1_14, Pull::Up),
                ).unwrap());
            }
            rmk::madula_module::LPPS => {
                let mut config = embassy_nrf::spim::Config::default();
                config.frequency = embassy_nrf::spim::Frequency::M1;
                config.mode = embassy_nrf::spim::MODE_1;
                #[cfg(madula_multi_host)]
                let spi = embassy_nrf::spim::Spim::new(
                    p.TWISPI0, p.P1_15, p.P1_13, p.P1_12, crate::lpps::Irqs, config,
                );
                #[cfg(not(madula_multi_host))]
                let spi = embassy_nrf::spim::Spim::new(
                    p.TWISPI0, crate::lpps::Irqs, p.P1_15, p.P1_13, p.P1_12, config,
                );
                spawner.spawn(crate::lpps::run(spi).unwrap());
            }
            rmk::madula_module::IQS => {
                let mut config = embassy_nrf::twim::Config::default();
                config.frequency = embassy_nrf::twim::Frequency::K400;
                config.sda_pullup = true;
                config.scl_pullup = true;
                static TX: static_cell::StaticCell<[u8; 32]> = static_cell::StaticCell::new();
                #[cfg(madula_multi_host)]
                let i2c = embassy_nrf::twim::Twim::new(
                    p.TWISPI1, p.P1_14, p.P1_13, crate::iqs9151::Irqs,
                    TX.init([0; 32]), config,
                );
                #[cfg(not(madula_multi_host))]
                let i2c = embassy_nrf::twim::Twim::new(
                    p.TWISPI1, crate::iqs9151::Irqs, p.P1_14, p.P1_13, config,
                    TX.init([0; 32]),
                );
                spawner.spawn(crate::iqs9151::run(i2c,
                    embassy_nrf::gpio::Input::new(p.P1_12, embassy_nrf::gpio::Pull::Up),
                ).unwrap());
            }
            _ => {}
        }
        #[cfg(feature = "lpps")]
        {
            let mut config = embassy_nrf::spim::Config::default();
            config.frequency = embassy_nrf::spim::Frequency::M1;
            config.mode = embassy_nrf::spim::MODE_1;
            #[cfg(madula_multi_host)]
            let spi = embassy_nrf::spim::Spim::new(
                p.TWISPI0, p.P1_15, p.P1_13, p.P1_12, crate::lpps::Irqs, config,
            );
            #[cfg(not(madula_multi_host))]
            let spi = embassy_nrf::spim::Spim::new(
                p.TWISPI0, crate::lpps::Irqs, p.P1_15, p.P1_13, p.P1_12, config,
            );
            spawner.spawn(crate::lpps::run(spi).unwrap());
        }

        #[cfg(feature = "iqs9151")]
        {
            let mut config = embassy_nrf::twim::Config::default();
            config.frequency = embassy_nrf::twim::Frequency::K400;
            config.sda_pullup = true;
            config.scl_pullup = true;
            static TX: static_cell::StaticCell<[u8; 32]> = static_cell::StaticCell::new();
            #[cfg(madula_multi_host)]
            let i2c = embassy_nrf::twim::Twim::new(
                p.TWISPI0, p.P1_14, p.P1_13, crate::iqs9151::Irqs,
                TX.init([0; 32]), config,
            );
            #[cfg(not(madula_multi_host))]
            let i2c = embassy_nrf::twim::Twim::new(
                p.TWISPI0, crate::iqs9151::Irqs, p.P1_14, p.P1_13, config,
                TX.init([0; 32]),
            );
            spawner.spawn(crate::iqs9151::run(i2c,
                embassy_nrf::gpio::Input::new(p.P1_12, embassy_nrf::gpio::Pull::Up),
            ).unwrap());
        }


        #[cfg(feature = "pmw3610")]
        {
            use embassy_nrf::gpio::{Output, Input, Flex, Level, OutputDrive, Pull};
            spawner.spawn(crate::pmw3610::run(
                Output::new(p.P1_13, Level::High, OutputDrive::Standard),
                Flex::new(p.P1_15),
                Output::new(p.P1_12, Level::High, OutputDrive::Standard),
                Input::new(p.P1_14, Pull::Up),
            ).unwrap());
        }
        #[cfg(feature = "battery-audit")]
        {
            let mut config = embassy_nrf::saadc::Config::default();
            config.oversample = embassy_nrf::saadc::Oversample::Over16x;
            let mut channel = embassy_nrf::saadc::ChannelConfig::single_ended(p.P0_02);
            channel.time = embassy_nrf::saadc::Time::_40US;
            let adc = embassy_nrf::saadc::Saadc::new(
                p.SAADC, crate::battery_audit::Irqs, config, [channel],
            );
            spawner.spawn(crate::battery_audit::run(adc).unwrap());
        }
        {
            use embassy_nrf::gpio::{Output, Level, OutputDrive};
            use embassy_nrf::pwm::{Config, Prescaler, SequenceLoad, SequencePwm};
            let mut config = Config::default();
            config.prescaler = Prescaler::Div1;
            config.max_duty = 20;
            config.sequence_load = SequenceLoad::Common;
            let pwm = SequencePwm::new_1ch(p.PWM0, p.P0_28, config).unwrap();
            spawner.spawn(crate::status_led::run(
                pwm,
                Output::new(p.P0_03, Level::High, OutputDrive::Standard),
                Output::new(p.P0_26, Level::High, OutputDrive::Standard),
                Output::new(p.P0_30, Level::High, OutputDrive::Standard),
                Output::new(p.P0_06, Level::High, OutputDrive::Standard),
            ).unwrap());
        }
        embassy_nrf::usb::Driver::new(
            p.USBD,
            Irqs,
            embassy_nrf::usb::vbus_detect::HardwareVbusDetect::new(Irqs),
        )
    }
}
