pub fn initialize() {}

pub fn is_running(_object: u32) -> bool {
    false
}

pub fn start(_device: u32) -> i32 {
    0
}

pub fn stop(_device: u32) -> i32 {
    0
}

pub fn zero_timestamp(_device: u32) -> Option<(f64, u64)> {
    None
}

pub fn will_do(_device: u32, _operation: u32) -> bool {
    false
}

pub fn transfer(_device: u32, _operation: u32, _buffer: &mut [f32]) {}
