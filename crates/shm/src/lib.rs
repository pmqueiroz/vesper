pub mod devices;
pub mod mapping;
pub mod ring;

pub use mapping::SharedRegion;
pub use ring::{Consumer, LocalRegion, Producer, RingError, init, local, region_len};

pub fn open_ring(name: &str, capacity: usize) -> std::io::Result<SharedRegion> {
    let mut region = SharedRegion::open_or_create(name, region_len(capacity))?;
    if region.created() {
        init(region.bytes_mut(), capacity).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    }
    Ok(region)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_ring_initializes_only_on_create() {
        let name = format!("vesper-t-ring-{}", std::process::id());
        SharedRegion::unlink(&name).unwrap();
        let first = open_ring(&name, 1024).unwrap();
        let mut tx = unsafe { Producer::attach(first.as_mut_ptr(), first.len()) }.unwrap();
        tx.push(&[1.0, 2.0]);
        let second = open_ring(&name, 1024).unwrap();
        let rx = unsafe { Consumer::attach(second.as_mut_ptr(), second.len()) }.unwrap();
        assert_eq!(rx.available(), 2);
        drop((first, second));
        SharedRegion::unlink(&name).unwrap();
    }
}
