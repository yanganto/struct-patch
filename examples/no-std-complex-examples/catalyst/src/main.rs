//! A catalyst in no-std, with a nested catalyst and a list of them.
//!
//! The generated `bind` and `decouple` name no `std` and no `Vec`: the only allocation
//! is the one the substrate field already asks for, `Vec<Server>`.
#![no_std]
#![no_main]
#![allow(clippy::empty_loop)]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;
use core::mem::MaybeUninit;
use cortex_m_rt::entry;
use cortex_m_semihosting::debug;
use linked_list_allocator::LockedHeap;
use no_std_substrate::{Config, Server, Tls};
use panic_semihosting as _;
use struct_patch::{Catalyst, Complex};

#[global_allocator]
static ALLOCATOR: LockedHeap = LockedHeap::empty();

const HEAP_SIZE: usize = 1024;
static mut HEAP: MaybeUninit<[u8; HEAP_SIZE]> = MaybeUninit::uninit();

#[derive(Debug, Default, PartialEq, Catalyst)]
#[catalyst(bind = Tls)]
#[complex(name = "ExtendedTls")]
#[complex(attribute(derive(Debug, PartialEq)))]
pub struct ExtraTls {
    pub pin: u8,
}

#[derive(Debug, Default, PartialEq, Catalyst)]
#[catalyst(bind = Server)]
#[complex(name = "ExtendedServer")]
#[complex(attribute(derive(Debug, PartialEq)))]
pub struct ExtraServer {
    pub weight: u8,
}

#[derive(Debug, Default, PartialEq, Catalyst)]
#[catalyst(bind = Config)]
#[complex(name = "ExtendedConfig")]
#[complex(attribute(derive(Debug, PartialEq)))]
pub struct ExtraConfig {
    /// In complex the field will be this conformation
    #[complex(conformation = ExtendedTls)]
    pub tls: ExtraTls,
    /// In complex the field will be this conformation
    #[complex(conformation = Vec<ExtendedServer>)]
    pub servers: Vec<ExtraServer>,
    pub extra_retry: u8,
}

#[entry]
fn main() -> ! {
    unsafe {
        ALLOCATOR
            .lock()
            .init(core::ptr::addr_of_mut!(HEAP) as *mut u8, HEAP_SIZE);
    }

    let substrate = Config {
        retry: 3,
        tls: Tls { verify: true },
        servers: vec![Server { port: 80 }, Server { port: 443 }],
    };
    let catalyst = ExtraConfig {
        tls: ExtraTls { pin: 9 },
        servers: vec![ExtraServer { weight: 1 }, ExtraServer { weight: 2 }],
        extra_retry: 7,
    };

    // bind goes into the nested catalyst and into each of the list
    let complex = catalyst.bind(substrate);
    assert_eq!(complex.retry, 3);
    assert_eq!(complex.extra_retry, 7);
    assert!(complex.tls.verify);
    assert_eq!(complex.tls.pin, 9);
    assert_eq!(complex.servers.len(), 2);
    assert_eq!(complex.servers[1].port, 443);
    assert_eq!(complex.servers[1].weight, 2);

    // decouple splits every level again
    let (catalyst, substrate) = complex.decouple();
    assert_eq!(catalyst.extra_retry, 7);
    assert_eq!(catalyst.tls.pin, 9);
    assert_eq!(catalyst.servers[0].weight, 1);
    assert_eq!(substrate.retry, 3);
    assert!(substrate.tls.verify);
    assert_eq!(substrate.servers[0].port, 80);

    debug::exit(Ok(()));
    loop {}
}
