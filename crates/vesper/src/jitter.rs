use crate::codec::MAX_PACKET;

#[derive(Debug, PartialEq, Eq)]
pub enum Playout<'a> {
    Frame(&'a [u8]),
    Lost,
    Idle,
}

struct Slot {
    seq: u32,
    filled: bool,
    len: usize,
    data: [u8; MAX_PACKET],
}

pub struct JitterBuffer {
    slots: Box<[Slot]>,
    target: usize,
    next: Option<u32>,
    newest: u32,
    misses: usize,
}

fn ahead(seq: u32, of: u32) -> i32 {
    seq.wrapping_sub(of) as i32
}

impl JitterBuffer {
    pub fn new(target: usize, capacity: usize) -> Self {
        assert!(target >= 1 && capacity > target * 2);
        let slots = (0..capacity)
            .map(|_| Slot {
                seq: 0,
                filled: false,
                len: 0,
                data: [0; MAX_PACKET],
            })
            .collect();
        Self {
            slots,
            target,
            next: None,
            newest: 0,
            misses: 0,
        }
    }

    pub fn buffered(&self) -> usize {
        self.slots.iter().filter(|slot| slot.filled).count()
    }

    fn reset(&mut self) {
        self.slots.iter_mut().for_each(|slot| slot.filled = false);
        self.next = None;
        self.misses = 0;
    }

    pub fn push(&mut self, seq: u32, payload: &[u8]) {
        if payload.len() > MAX_PACKET {
            return;
        }
        let capacity = self.slots.len() as i32;
        if let Some(next) = self.next {
            let distance = ahead(seq, next);
            if distance < 0 {
                return;
            }
            if distance >= capacity {
                self.reset();
            }
        } else if self.buffered() > 0 && ahead(seq, self.newest).abs() >= capacity {
            self.reset();
        }
        if self.buffered() == 0 || ahead(seq, self.newest) > 0 {
            self.newest = seq;
        }
        let index = seq as usize % self.slots.len();
        let slot = &mut self.slots[index];
        slot.seq = seq;
        slot.filled = true;
        slot.len = payload.len();
        slot.data[..payload.len()].copy_from_slice(payload);
    }

    fn oldest(&self) -> Option<u32> {
        self.slots
            .iter()
            .filter(|slot| slot.filled)
            .map(|slot| slot.seq)
            .min_by_key(|&seq| ahead(seq, self.newest))
    }

    pub fn pop(&mut self) -> Playout<'_> {
        let next = match self.next {
            Some(next) => next,
            None => {
                if self.buffered() < self.target {
                    return Playout::Idle;
                }
                self.oldest().unwrap()
            }
        };
        let next = self.skip_excess(next);
        self.next = Some(next.wrapping_add(1));
        let index = next as usize % self.slots.len();
        if self.slots[index].filled && self.slots[index].seq == next {
            self.misses = 0;
            let slot = &mut self.slots[index];
            slot.filled = false;
            return Playout::Frame(&slot.data[..slot.len]);
        }
        self.misses += 1;
        if self.misses > self.slots.len() {
            self.reset();
            return Playout::Idle;
        }
        Playout::Lost
    }

    fn skip_excess(&mut self, mut next: u32) -> u32 {
        let limit = (self.target * 2) as i32;
        while ahead(self.newest, next) >= limit {
            let index = next as usize % self.slots.len();
            if self.slots[index].seq == next {
                self.slots[index].filled = false;
            }
            next = next.wrapping_add(1);
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(jb: &mut JitterBuffer) -> Option<u8> {
        match jb.pop() {
            Playout::Frame(bytes) => Some(bytes[0]),
            Playout::Lost => Some(0),
            Playout::Idle => None,
        }
    }

    #[test]
    fn waits_for_target_depth_before_playing() {
        let mut jb = JitterBuffer::new(3, 16);
        jb.push(10, &[1]);
        jb.push(11, &[2]);
        assert_eq!(jb.pop(), Playout::Idle);
        jb.push(12, &[3]);
        assert_eq!(frame(&mut jb), Some(1));
        assert_eq!(frame(&mut jb), Some(2));
        assert_eq!(frame(&mut jb), Some(3));
    }

    #[test]
    fn reorders_out_of_order_packets() {
        let mut jb = JitterBuffer::new(3, 16);
        jb.push(2, &[3]);
        jb.push(0, &[1]);
        jb.push(1, &[2]);
        assert_eq!(
            [frame(&mut jb), frame(&mut jb), frame(&mut jb)],
            [Some(1), Some(2), Some(3)]
        );
    }

    #[test]
    fn reports_gaps_as_lost() {
        let mut jb = JitterBuffer::new(2, 16);
        jb.push(0, &[1]);
        jb.push(2, &[3]);
        assert_eq!(jb.pop(), Playout::Frame(&[1]));
        assert_eq!(jb.pop(), Playout::Lost);
        assert_eq!(jb.pop(), Playout::Frame(&[3]));
    }

    #[test]
    fn drops_late_packets() {
        let mut jb = JitterBuffer::new(1, 16);
        jb.push(5, &[5]);
        assert_eq!(jb.pop(), Playout::Frame(&[5]));
        jb.push(4, &[4]);
        assert_eq!(jb.buffered(), 0);
    }

    #[test]
    fn handles_sequence_wraparound() {
        let mut jb = JitterBuffer::new(2, 16);
        jb.push(u32::MAX, &[1]);
        jb.push(0, &[2]);
        jb.push(1, &[3]);
        assert_eq!(
            [frame(&mut jb), frame(&mut jb), frame(&mut jb)],
            [Some(1), Some(2), Some(3)]
        );
    }

    #[test]
    fn skips_ahead_when_backlog_grows() {
        let mut jb = JitterBuffer::new(2, 16);
        for seq in 0..6 {
            jb.push(seq, &[seq as u8 + 1]);
        }
        assert_eq!(frame(&mut jb), Some(3));
        assert_eq!(frame(&mut jb), Some(4));
    }

    #[test]
    fn resyncs_after_large_jump() {
        let mut jb = JitterBuffer::new(1, 16);
        jb.push(0, &[1]);
        assert_eq!(jb.pop(), Playout::Frame(&[1]));
        jb.push(1000, &[9]);
        assert_eq!(jb.pop(), Playout::Frame(&[9]));
    }

    #[test]
    fn goes_idle_after_sustained_silence() {
        let mut jb = JitterBuffer::new(1, 4);
        jb.push(0, &[1]);
        assert_eq!(jb.pop(), Playout::Frame(&[1]));
        for _ in 0..4 {
            assert_eq!(jb.pop(), Playout::Lost);
        }
        assert_eq!(jb.pop(), Playout::Idle);
        assert_eq!(jb.pop(), Playout::Idle);
    }

    #[test]
    fn ignores_oversized_payloads() {
        let mut jb = JitterBuffer::new(1, 4);
        jb.push(0, &[0; MAX_PACKET + 1]);
        assert_eq!(jb.buffered(), 0);
    }
}
