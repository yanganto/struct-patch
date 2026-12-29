//! The substrate of the no-std catalyst example.
//!
//! A substrate crate can be `#![no_std]`. `expose` prints for the build script of the
//! crate that binds it; the build script is compiled for the host, so it prints there,
//! and on the target the same call is empty.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use struct_patch::Substrate;

/// A group of a group
#[derive(Debug, Default, PartialEq, Substrate)]
pub struct Tls {
    pub verify: bool,
}

/// One of a list of groups
#[derive(Debug, Default, PartialEq, Substrate)]
pub struct Server {
    pub port: u16,
}

#[derive(Debug, Default, PartialEq, Substrate)]
pub struct Config {
    pub retry: u8,
    pub tls: Tls,
    pub servers: Vec<Server>,
}
