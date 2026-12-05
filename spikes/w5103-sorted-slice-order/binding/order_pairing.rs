#![allow(dead_code)]

use std::cmp::Ordering;
use std::marker::PhantomData;

pub enum GoCmp {}
pub enum IeeeTotal {}

pub trait OrderDescriptor {}
impl OrderDescriptor for GoCmp {}
impl OrderDescriptor for IeeeTotal {}

pub struct Sorted<O: OrderDescriptor> {
    keys: Vec<f64>,
    marker: PhantomData<O>,
}

impl<O: OrderDescriptor> Sorted<O> {
    pub fn from_bits(bits: &[u64]) -> Self {
        Self {
            keys: bits.iter().copied().map(f64::from_bits).collect(),
            marker: PhantomData,
        }
    }
}

pub struct GoCmpLookup;

pub trait LookupAccepts<O: OrderDescriptor> {}
impl LookupAccepts<GoCmp> for GoCmpLookup {}

impl GoCmpLookup {
    pub fn search<O: OrderDescriptor>(&self, view: &Sorted<O>, key: f64) -> Option<usize>
    where
        Self: LookupAccepts<O>,
    {
        view.keys
            .binary_search_by(|probe| go_cmp(*probe, key))
            .ok()
    }
}

fn go_cmp(a: f64, b: f64) -> Ordering {
    match (a.is_nan(), b.is_nan()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => a.partial_cmp(&b).expect("non-NaN partial order"),
    }
}
