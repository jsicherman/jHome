use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel};

use crate::events::{
    radio::{RadioEvent, RadioRequest},
    touch::TouchEvent,
};

pub mod radio;
pub mod touch;

#[derive(Debug, Clone, Copy)]
pub enum SystemEvent {
    Radio(RadioEvent),
    Touch(TouchEvent),
}

#[derive(Debug, Clone, Copy)]
pub enum SystemRequest {
    Radio(RadioRequest),
}

pub struct EventBus<const INBOUND_CAPACITY: usize, const OUTBOUND_CAPACITY: usize> {
    inbound: Channel<CriticalSectionRawMutex, SystemEvent, INBOUND_CAPACITY>,
    net_outbound: Channel<CriticalSectionRawMutex, SystemRequest, OUTBOUND_CAPACITY>,
}

impl<const INBOUND_CAPACITY: usize, const OUTBOUND_CAPACITY: usize> Default
    for EventBus<INBOUND_CAPACITY, OUTBOUND_CAPACITY>
{
    fn default() -> Self {
        Self::new()
    }
}

impl<const INBOUND_CAPACITY: usize, const OUTBOUND_CAPACITY: usize>
    EventBus<INBOUND_CAPACITY, OUTBOUND_CAPACITY>
{
    pub fn new() -> Self {
        Self {
            inbound: Channel::new(),
            net_outbound: Channel::new(),
        }
    }

    pub fn inbound(&self) -> &Channel<CriticalSectionRawMutex, SystemEvent, INBOUND_CAPACITY> {
        &self.inbound
    }
    pub fn net_outbound(
        &self,
    ) -> &Channel<CriticalSectionRawMutex, SystemRequest, OUTBOUND_CAPACITY> {
        &self.net_outbound
    }
}
