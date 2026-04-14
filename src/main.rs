#![no_std]
#![no_main]

mod sbus;

use defmt::*;
use defmt_rtt as _;
use embassy_stm32::{Peri, bind_interrupts, peripherals};
use embassy_stm32::gpio::{AnyPin, Level, Output, Speed};
use embassy_stm32::usart::{UartRx, InterruptHandler as UsartInterruptHandler};
use embassy_stm32::dma::{InterruptHandler as DmaInterruptHandler};
use embassy_stm32::mode::Async;
use embassy_time::{Duration, Ticker, Timer};



use panic_probe as _;

use embassy_executor::Spawner;


bind_interrupts!(
    struct Irqs {
        USART2 => UsartInterruptHandler<peripherals::USART2>;
        DMA1_CHANNEL7 => DmaInterruptHandler<peripherals::DMA1_CH7>;
        DMA1_CHANNEL6 => DmaInterruptHandler<peripherals::DMA1_CH6>;
    }
);


#[embassy_executor::task]
async fn blink_task(pin: Peri<'static, AnyPin>) {
    let mut led = Output::new(pin, Level::Low, Speed::Low);
    let mut ticker = Ticker::every(Duration::from_millis(500));
    loop {
        led.toggle();
        ticker.next().await;
    }
}


#[embassy_executor::task]
async fn sbus_task(uart: UartRx<'static, Async>) {

    let mut sbus = sbus::Sbus::<8>::new(uart);
    let mut ticker = Ticker::every(Duration::from_hz(20));
    
    loop {
        sbus.read_frame_with_idle().await;
        if sbus.is_failsafe() {
            debug!("SBUS failsafe activated!");
        }
        info!("{}", sbus);
        ticker.next().await;
    }
}

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let p = embassy_stm32::init(Default::default());

    let uart = UartRx::new(
        p.USART2, 
        p.PA3, 
        p.DMA1_CH6, 
        Irqs, 
        sbus::Sbus::<8>::uart_config()).expect("USART configuration error");

    spawner.spawn(sbus_task(uart).unwrap());
    info!("SBUS task spawned");

    spawner.spawn(blink_task(p.PB3.into()).unwrap());
    info!("Blink task spawned");

    loop {
        Timer::after_millis(10000).await;
    }
}
