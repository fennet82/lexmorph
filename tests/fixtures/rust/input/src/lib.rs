use bla_core::BlaClient;

/// Bla settings.
pub struct BlaSettings {
    pub bla_count: u32,
}

pub fn make_bla(bla_count: u32) -> BlaSettings {
    BlaSettings { bla_count }
}

const MAX_BLA: u32 = 3;
