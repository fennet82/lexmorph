use bla_core::BlaClient;

/// Hello settings.
pub struct HelloSettings {
    pub hello_count: u32,
}

pub fn make_hello(hello_count: u32) -> HelloSettings {
    HelloSettings { hello_count }
}

const MAX_HELLO: u32 = 3;
