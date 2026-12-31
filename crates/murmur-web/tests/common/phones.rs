//! Phones that are kept in memory only.

use std::sync::{Arc, Mutex};

use murmur_web::{Phone, PhoneStore};

#[derive(Default, Clone)]
pub struct Memory(pub Arc<Mutex<Vec<Phone>>>);

impl PhoneStore for Memory {
    fn load(&self) -> Result<Vec<Phone>, String> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn save(&self, phones: &[Phone]) -> Result<(), String> {
        *self.0.lock().unwrap() = phones.to_vec();
        Ok(())
    }
}
