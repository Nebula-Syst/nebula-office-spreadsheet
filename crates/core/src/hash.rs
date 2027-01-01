//! Tabla hash rápida para claves de celda.

use std::{collections::{HashMap, HashSet}, hash::{BuildHasherDefault, Hasher}};

#[derive(Default, Clone)]
pub struct Fast(u64);
impl Hasher for Fast {
    fn finish(&self) -> u64 { self.0 ^ (self.0 >> 32) }
    fn write(&mut self, bytes: &[u8]) { for b in bytes { self.write_u32(*b as u32); } }
    fn write_u32(&mut self, n: u32) { self.0 = (self.0.rotate_left(5) ^ n as u64).wrapping_mul(0x517c_c1b7_2722_0a95); }
}
pub type Map<K, V> = HashMap<K, V, BuildHasherDefault<Fast>>;
pub type Set<K> = HashSet<K, BuildHasherDefault<Fast>>;
