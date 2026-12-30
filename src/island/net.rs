//! How much goes in and out of this computer. Windows counts it anyway for every network adapter: that number is read now and then, and nothing
//! of what goes through it.
use std::time::Instant;
use windows::Win32::Foundation::NO_ERROR;
use windows::Win32::NetworkManagement::IpHelper::{GetBestInterface, GetIfEntry2, MIB_IF_ROW2};

/// The adapter that leads out, the same one the address on the card is taken from. Others would count the same twice.
#[derive(Default)]
pub struct Net {
    last: Option<(u32, [u64; 2], Instant)>, // which adapter, bytes in and out since it is there, and when that was
    pub rate: Option<[f64; 2]>, // bytes a second, in and out
}

impl Net {
    pub fn read(&mut self) {
        match look() {
            Some((adapter, bytes)) => self.count(adapter, bytes, Instant::now()),
            None => self.forget(),
        }
    }

    fn count(&mut self, adapter: u32, bytes: [u64; 2], at: Instant) {
        let last = self.last.replace((adapter, bytes, at));
        // another one, or one that began to count anew, says nothing yet
        self.rate = last.filter(|l| l.0 == adapter && bytes[0] >= l.1[0] && bytes[1] >= l.1[1]).and_then(|l| {
            let t = at.saturating_duration_since(l.2).as_secs_f64();
            (t > 0.).then(|| [0, 1].map(|k| (bytes[k] - l.1[k]) as f64 / t))
        });
    }

    pub fn forget(&mut self) {
        *self = Self::default();
    }
}

fn look() -> Option<(u32, [u64; 2])> {
    let mut n = 0;
    // an address nobody has. Nothing is sent there: that is only how Windows is asked for the way out
    if unsafe { GetBestInterface(u32::from_ne_bytes([192, 0, 2, 1]), &mut n) } != 0 {
        return None;
    }
    let mut row = MIB_IF_ROW2 { InterfaceIndex: n, ..Default::default() };
    (unsafe { GetIfEntry2(&mut row) } == NO_ERROR).then_some((n, [row.InOctets, row.OutOctets]))
}

/// "0 KB/s", "120 KB/s", "3.2 MB/s": never longer than eight letters.
pub fn says(rate: f64) -> String {
    let (kb, mb, gb) = (rate / 1024., rate / (1u64 << 20) as f64, rate / (1u64 << 30) as f64);
    if kb < 999.5 {
        format!("{kb:.0} KB/s")
    } else if mb < 9.95 {
        format!("{mb:.1} MB/s")
    } else if mb < 999.5 {
        format!("{mb:.0} MB/s")
    } else {
        format!("{gb:.1} GB/s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn only_what_one_adapter_counts_between_two_looks_is_a_speed() {
        let (mut n, t, s) = (Net::default(), Instant::now(), Duration::from_secs);
        n.count(3, [1000, 50], t);
        assert_eq!(n.rate, None);
        n.count(3, [5000, 250], t + s(2));
        assert_eq!(n.rate, Some([2000., 100.]));
        n.count(7, [9_000_000, 900], t + s(3));
        assert_eq!(n.rate, None, "another network");
        n.count(7, [10, 10], t + s(4));
        assert_eq!(n.rate, None, "it began anew");
        n.count(7, [10, 10], t + s(5));
        assert_eq!(n.rate, Some([0., 0.]));
    }

    #[test]
    fn a_speed_is_short() {
        assert_eq!([0., 300., 122_880., 1_023_000., 3_355_443., 10_460_000., 58_720_256., 1_288_490_189.].map(says), ["0 KB/s", "0 KB/s", "120 KB/s", "999 KB/s", "3.2 MB/s", "10 MB/s", "56 MB/s", "1.2 GB/s"]);
        assert!((0..200).map(|i| 1.15f64.powi(i)).filter(|r| *r < 1e10).all(|r| says(r).len() <= 8));
    }

    #[test]
    fn asking_for_it_takes_no_time() {
        let t = Instant::now();
        (0..20).for_each(|_| { look(); });
        println!("{:?} for one look", t.elapsed() / 20);
        assert!(t.elapsed() < Duration::from_millis(400));
    }
}
