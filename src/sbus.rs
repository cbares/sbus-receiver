use sbus_rs::channels_parsing;
use embassy_time::{Duration, with_timeout};
use defmt::{warn, Format, Formatter};
use embassy_stm32::usart::UartRx;
use embassy_stm32::mode::Async;

const SBUS_TIMEOUT: Duration = Duration::from_millis(100);

pub struct Sbus<const N: usize> {
    sbus: UartRx<'static, Async>,
    frame: [u8; sbus_rs::SBUS_FRAME_LENGTH],
    channels: [u16; sbus_rs::CHANNEL_COUNT],
    failsafe: bool,
    frame_lost_counter: usize
}

impl<const N: usize> Sbus<N> {
    pub fn new(uart: UartRx<'static, Async>) -> Self {
        Self { 
            sbus: uart,
            frame: [0; sbus_rs::SBUS_FRAME_LENGTH],
            channels: [0; sbus_rs::CHANNEL_COUNT],
            failsafe: false,
            frame_lost_counter: 0
        }
    }

    pub fn is_failsafe(&self) -> bool {
        self.failsafe
    }

    pub fn get_channels(&self) -> &[u16] {
        &self.channels[..N]
    }

    pub fn get_channel(&self, index: usize) -> Option<u16> {
        if index < N {
            Some(self.channels[index])
        } else {
            None
        }
    }

    pub fn get_channel_state(&self, index: usize) -> Option<TriState> {
        match self.get_channel(index) {
            Some(value) => Some(TriState::get_state(value)),
            None => None
        }
    }

    fn parse_frame(&mut self) -> Result<(), &'static str> {
        if self.frame[0] != 0x0F {
            return Err("Invalid SBUS frame: incorrect start byte");
        }
        if self.frame[24] != 0 {
            return Err("Invalid SBUS frame: incorrect end byte");
        }
        self.channels = channels_parsing(&self.frame);
        self.failsafe = (self.frame[23] & 0x08) != 0;
        if (self.frame[23] & 0x04) != 0 {
            self.frame_lost_counter += 1;
        }
        Ok(())
    }

    pub async fn read_frame_with_idle(& mut self) {
        let mut count = 0;
        loop{

            match with_timeout(SBUS_TIMEOUT, self.sbus.read_until_idle(&mut self.frame)).await {
                Ok(Ok(sbus_rs::SBUS_FRAME_LENGTH)) => {
                    match self.parse_frame() {
                        Ok(_) => {
                            return;
                        }
                        Err(e) => {
                            // Frame parsing error occurred, give up and return
                            warn!("Frame parsing error: {}", e);
                            self.failsafe = true;
                            return;
                        }
                    }
                },
                Ok(Ok(_)) => {
                    // Received incomplete SBUS frame, try again up to 5 times before giving up
                    count += 1;
                    if count > 5 {
                        warn!("Received incomplete SBUS frame after 5 attempts, giving up");
                        self.failsafe = true;
                        return;
                    }
                    continue;
                }
                Ok(Err(e)) => {
                    // UART error occurred while reading SBUS frame, give up and return
                    warn!("UART error: {}", e);
                    self.failsafe = true;
                    return;
                }
                Err(e) => {
                    // Timeout occurred while waiting for SBUS frame, give up and return
                    warn!("SBUS read timeout: {}", e);
                    self.failsafe = true;
                    // FIXME: clear DMA buffer to avoid reading stale data on next attempt
                    return;
                }
            }
        }
    }

    /// Uart configuration for SBUS communication:
    /// - Baudrate: 100000
    /// - Data bits: 8
    /// - Parity: Even
    /// - Stop bits: 2
    /// - Invert RX: true
    pub fn uart_config() -> embassy_stm32::usart::Config {
        let mut sbus_config = embassy_stm32::usart::Config::default();
        sbus_config.baudrate = 100000;
        sbus_config.data_bits = embassy_stm32::usart::DataBits::DataBits8;
        sbus_config.parity = embassy_stm32::usart::Parity::ParityEven;
        sbus_config.stop_bits = embassy_stm32::usart::StopBits::STOP2;
        sbus_config.invert_rx = true;
        sbus_config
    }
}

impl<const N: usize> Format for Sbus<N> {
    fn format(&self, f: Formatter) {
        if self.is_failsafe() {
            defmt::write!(f, "SBUS: FAILSAFE | frame_lost={}", self.frame_lost_counter);
            return;
        } 

        defmt::write!(f, "SBUS: [");
        for i in 0..N {
            if i != 0 {
                defmt::write!(f, ", ");
            }
            defmt::write!(f, "ch{}={:04}", i + 1, self.channels[i]);
        }

        defmt::write!(f, "]");

    }
}


pub enum ChannelState {
    Tri,
    Bool,
    Value,
    None
}
pub enum TriState {
    Low,
    Mid,
    High
}

impl TriState {
    pub fn get_state(value: u16) -> TriState {
        match value {
            0..=599 => TriState::Low,
            600..=1399 => TriState::Mid,
            _ => TriState::High
        }
    }
}

pub enum  BoolState {
    False,
    True
}

impl BoolState {
    pub fn get_state(value: u16) -> BoolState {
        if value < 1000 {
            BoolState::False
        } else {
            BoolState::True
        }
    }
}

pub enum ValueState {
    Value(u16)
}