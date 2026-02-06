#![no_std]
#![no_main]
#![deny(clippy::mem_forget)]
#![deny(clippy::large_stack_frames)]

extern crate alloc;

use embassy_executor::Spawner;
use esp_backtrace as _;
use esp_hal::Config;
use esp_hal::clock::CpuClock;
use esp_hal::time::Rate;
use esp_hal::timer::timg::TimerGroup;
use esp_hub75::framebuffer::plain::DmaFrameBuffer;
use esp_hub75::framebuffer::{compute_frame_count, compute_rows};
use esp_hub75::{Hub75, Hub75Pins16};
use esp_println::logger;
use home_controller::BoardOrchestrator;
use home_controller::drawing::canvas::Canvas;
use home_controller::drawing_core::Origin;
use home_controller::drawing_core::canvas::LightCanvas;

esp_bootloader_esp_idf::esp_app_desc!();

#[allow(clippy::large_stack_frames)]
#[esp_rtos::main]
async fn main(spawner: Spawner) -> ! {
    /* Initialize resources */

    logger::init_logger_from_env();

    let config = Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(config);

    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 65536);
    esp_alloc::heap_allocator!(size: 64 * 1024);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    let sw_interrupt =
        esp_hal::interrupt::software::SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
    esp_rtos::start(timg0.timer0, sw_interrupt.software_interrupt0);

    /* Initialize board orchestrator */

    const WIDTH: u32 = 64 * 2;
    const HEIGHT: u32 = 32;
    const BITS: u8 = 4;

    type FBType = DmaFrameBuffer<
        { HEIGHT as usize },
        { WIDTH as usize },
        { compute_rows(HEIGHT as usize) },
        BITS,
        { compute_frame_count(BITS) },
    >;
    let (_, tx_descriptors) = esp_hal::dma_descriptors!(0, FBType::dma_buffer_size_bytes());

    let mut orchestrator = BoardOrchestrator::<
        Canvas<
            { (WIDTH * HEIGHT) as usize },
            { WIDTH as usize },
            { HEIGHT as usize },
            BITS,
            { compute_rows(HEIGHT as usize) },
            { compute_frame_count(BITS) },
            { Origin::TopLeft as u8 },
        >,
        WIDTH,
        HEIGHT,
    >::new(Some(peripherals.WIFI), Some(peripherals.BT), None, &spawner);

    let hub75 = Hub75::new_async(
        peripherals.PARL_IO,
        Hub75Pins16 {
            red1: peripherals.GPIO15.into(),
            blu1: peripherals.GPIO4.into(),
            red2: peripherals.GPIO22.into(),
            blu2: peripherals.GPIO5.into(),
            addr0: peripherals.GPIO20.into(),
            addr2: peripherals.GPIO8.into(),
            clock: peripherals.GPIO10.into(),
            blank: peripherals.GPIO9.into(),
            grn1: peripherals.GPIO23.into(),
            grn2: peripherals.GPIO21.into(),
            addr1: peripherals.GPIO6.into(),
            addr3: peripherals.GPIO7.into(),
            addr4: peripherals.GPIO11.into(),
            latch: peripherals.GPIO0.into(),
        },
        peripherals.DMA_CH0,
        tx_descriptors,
        Rate::from_mhz(12),
    )
    .unwrap();

    orchestrator.canvas_mut().inner_mut().attach(hub75);
    orchestrator.init();
    orchestrator.run().await
}
