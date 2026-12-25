//! Machines whose disk is in memory, and can be made to fail.
#![allow(dead_code)]

use std::{
    io,
    sync::{Arc, Mutex, MutexGuard},
};

use murmur_engine::Engine;
use murmur_store::{Disk, Space, Store};
use redb::{BackendError, StorageBackend};

use super::open_on;

#[derive(Debug)]
pub struct State {
    data: Vec<u8>,
    /// Writes until the disk is full.
    pub left: Option<usize>,
    /// How often it was waited for.
    pub syncs: usize,
    /// Bytes read so far.
    pub read: usize,
    pub space: Space,
}

#[derive(Debug, Clone)]
pub struct Memory(Arc<Mutex<State>>);

impl Memory {
    pub fn new() -> Self {
        let space = Space {
            free: 1 << 40,
            total: 1 << 41,
        };
        Self(Arc::new(Mutex::new(State {
            data: Vec::new(),
            left: None,
            syncs: 0,
            read: 0,
            space,
        })))
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    fn spend(&self) -> Result<MutexGuard<'_, State>, BackendError> {
        let mut state = self.state();
        match &mut state.left {
            Some(0) => return Err(io::Error::from(io::ErrorKind::StorageFull).into()),
            Some(left) => *left -= 1,
            None => {}
        }
        Ok(state)
    }

    pub fn store(&self, seed: u8) -> Store {
        let (disk, measured) = (self.clone(), self.clone());
        let disk = Disk::custom(move || Ok(disk.clone()), move || Ok(measured.state().space));
        Store::open_on(disk, &[seed; 32]).unwrap()
    }

    pub fn engine(&self, seed: u8) -> Engine {
        open_on(self.store(seed), seed)
    }
}

impl StorageBackend for Memory {
    fn len(&self) -> Result<u64, BackendError> {
        Ok(self.state().data.len() as u64)
    }

    fn read(&self, offset: u64, out: &mut [u8]) -> Result<(), BackendError> {
        let start = offset as usize;
        let mut state = self.state();
        state.read += out.len();
        out.copy_from_slice(&state.data[start..start + out.len()]);
        Ok(())
    }

    fn set_len(&self, len: u64) -> Result<(), BackendError> {
        self.spend()?.data.resize(len as usize, 0);
        Ok(())
    }

    fn sync_data(&self) -> Result<(), BackendError> {
        self.spend()?.syncs += 1;
        Ok(())
    }

    fn write(&self, offset: u64, data: &[u8]) -> Result<(), BackendError> {
        let start = offset as usize;
        self.spend()?.data[start..start + data.len()].copy_from_slice(data);
        Ok(())
    }
}
