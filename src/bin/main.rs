#![no_std]
#![no_main]
#![deny(clippy::mem_forget)]
#![deny(clippy::large_stack_frames)]

extern crate alloc;

use core::pin::pin;

use embassy_executor::Spawner;
use embassy_sync::blocking_mutex::raw::{CriticalSectionRawMutex, NoopRawMutex};
use esp_backtrace as _;
use esp_hal::{Config, clock::CpuClock, time::Rate, timer::timg::TimerGroup};
use esp_hub75::{
    Hub75, Hub75Pins16,
    framebuffer::{compute_frame_count, compute_rows, plain::DmaFrameBuffer},
};
use esp_println::logger;
use esp_radio::Controller;
use home_controller::{
    BoardOrchestrator,
    drawing::{core::Origin, hub75::canvas::Canvas},
};
use rs_matter::{
    clusters,
    crypto::{Crypto, SharedRand, default_crypto},
    dm::{
        Async, Dataver, EmptyHandler, EpClMatcher, Node,
        clusters::{
            desc::{self, ClusterHandler},
            on_off::{self, OnOffHooks, test::TestOnOffDeviceLogic},
        },
        devices::{
            DEV_TYPE_ON_OFF_LIGHT,
            test::{DAC_PRIVKEY, TEST_DEV_ATT, TEST_DEV_COMM, TEST_DEV_DET},
        },
    },
};
use rs_matter::{
    devices,
    dm::{Endpoint, networks::wireless::Wifi},
};
use rs_matter_embassy::wireless::{EmbassyWifi, EmbassyWirelessMatterStack};
use rs_matter_embassy::{epoch::epoch, matter::utils::init::InitMaybeUninit};
use rs_matter_embassy::{eth::EmbassyNetContext, wireless::esp::EspWifiDriver};
use rs_matter_stack::{persist::DummyKvBlobStore, rand::reseeding_csprng};
use static_cell::StaticCell;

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
    >::new("jHome", peripherals.WIFI, peripherals.BT, None, &spawner)
    .unwrap();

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

    let stack: &mut EmbassyWirelessMatterStack<'static, 16500, Wifi, EmbassyNetContext, ()> =
        alloc::boxed::Box::leak::<'static>(alloc::boxed::Box::<
            EmbassyWirelessMatterStack<16500, Wifi, EmbassyNetContext, ()>,
        >::new_uninit())
        .init_with(EmbassyWirelessMatterStack::init(
            &TEST_DEV_DET,
            TEST_DEV_COMM,
            &TEST_DEV_ATT,
            epoch,
        ));

    let _trng_source = esp_hal::rng::TrngSource::new(peripherals.RNG, peripherals.ADC1);
    let crypto = rs_matter::crypto::backend::rustcrypto::RustCrypto::new(
        reseeding_csprng(esp_hal::rng::Trng::try_new().unwrap(), 1000).unwrap(),
        DAC_PRIVKEY,
    );

    let mut weak_rand = crypto.weak_rand().unwrap();

    let on_off = on_off::OnOffHandler::new_standalone(
        Dataver::new_rand(&mut weak_rand),
        LIGHT_ENDPOINT_ID,
        TestOnOffDeviceLogic::new(true),
    );

    let handler = EmptyHandler
        // Our on-off cluster, on Endpoint 1
        .chain(
            EpClMatcher::new(
                Some(LIGHT_ENDPOINT_ID),
                Some(TestOnOffDeviceLogic::CLUSTER.id),
            ),
            on_off::HandlerAsyncAdaptor(&on_off),
        )
        // Each Endpoint needs a Descriptor cluster too
        // Just use the one that `rs-matter` provides out of the box
        .chain(
            EpClMatcher::new(Some(LIGHT_ENDPOINT_ID), Some(desc::DescHandler::CLUSTER.id)),
            Async(desc::DescHandler::new(Dataver::new_rand(&mut weak_rand)).adapt()),
        );

    // Create the persister & load any previously saved state
    // `EmbassyPersist`+`EmbassyKvBlobStore` saves to a user-supplied NOR Flash region
    // However, for this demo and for simplicity, we use a dummy persister that does nothing
    let persist = stack
        .create_persist_with_comm_window(&crypto, DummyKvBlobStore)
        .await
        .unwrap();

    static INIT: StaticCell<Controller<'static>> = StaticCell::new();
    let init = INIT.init_with(|| esp_radio::init().unwrap());

    let wifi: EmbassyWifi<
        'static,
        EspWifiDriver<'static, 'static>,
        &SharedRand<CriticalSectionRawMutex, _>,
    > = EmbassyWifi::new(
        EspWifiDriver::new(init, peripherals.WIFI, peripherals.BT),
        weak_rand,
        true, // Use a random BLE address
        stack,
    );

    // Run the Matter stack with our handler
    // Using `pin!` is completely optional, but reduces the size of the final future
    //
    // This step can be repeated in that the stack can be stopped and started multiple times, as needed.
    let matter = pin!(stack.run_coex(
        // The Matter stack needs to instantiate an `embassy-net` `Driver` and `Controller`
        wifi,
        // The Matter stack needs a persister to store its state
        &persist,
        // The crypto provider
        &crypto,
        // Our `AsyncHandler` + `AsyncMetadata` impl
        (NODE, handler),
        // No user future to run
        (),
    ));

    // Run Matter
    matter.await.unwrap();

    loop {}

    //orchestrator.attach(hub75);
    //orchestrator.run().await
}

/// Endpoint 0 (the root endpoint) always runs
/// the hidden Matter system clusters, so we pick ID=1
const LIGHT_ENDPOINT_ID: u16 = 1;

/// The Matter Light device Node
const NODE: Node = Node {
    id: 0,
    endpoints: &[
        EmbassyWirelessMatterStack::<0, Wifi, ()>::root_endpoint(),
        Endpoint {
            id: LIGHT_ENDPOINT_ID,
            device_types: devices!(DEV_TYPE_ON_OFF_LIGHT),
            clusters: clusters!(desc::DescHandler::CLUSTER, TestOnOffDeviceLogic::CLUSTER),
        },
    ],
};
