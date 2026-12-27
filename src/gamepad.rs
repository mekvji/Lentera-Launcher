//! Gamepad lewat antarmuka joystick Linux (/dev/input/js*), tanpa pustaka tambahan.

use std::{fs, io::Read, sync::mpsc, thread, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pad {
    Up,
    Down,
    Left,
    Right,
    Accept,
    Back,
}

/// Satu kejadian joystick 8 byte. `held` menyimpan arah sumbu agar tidak berulang.
fn decode(event: [u8; 8], held: &mut [i8; 8]) -> Option<Pad> {
    let value = i16::from_le_bytes([event[4], event[5]]);
    let (kind, number) = (event[6], usize::from(event[7]));
    match kind {
        // Tombol ditekan (tata letak Xbox: A = 0, B = 1).
        1 if value == 1 => match number {
            0 => Some(Pad::Accept),
            1 => Some(Pad::Back),
            _ => None,
        },
        // Stik kiri (0, 1) dan D-pad (6, 7).
        2 if matches!(number, 0 | 1 | 6 | 7) => {
            let direction = if value > 16_000 { 1 } else if value < -16_000 { -1 } else { 0 };
            if std::mem::replace(&mut held[number], direction) == direction {
                return None;
            }
            match (number % 2 == 0, direction) {
                (true, -1) => Some(Pad::Left),
                (true, 1) => Some(Pad::Right),
                (false, -1) => Some(Pad::Up),
                (false, 1) => Some(Pad::Down),
                _ => None,
            }
        }
        // Kejadian awal (bit 0x80) diabaikan.
        _ => None,
    }
}

pub fn listen(ctx: eframe::egui::Context) -> mpsc::Receiver<Pad> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || loop {
        if let Some(mut device) = (0..4).find_map(|i| fs::File::open(format!("/dev/input/js{i}")).ok()) {
            let (mut event, mut held) = ([0; 8], [0; 8]);
            while device.read_exact(&mut event).is_ok() {
                if let Some(pad) = decode(event, &mut held) {
                    if tx.send(pad).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            }
        }
        // Belum ada gamepad, atau baru dicabut.
        thread::sleep(Duration::from_secs(2));
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_buttons_and_axes_once() {
        let event = |value: i16, kind, number| {
            let v = value.to_le_bytes();
            [0, 0, 0, 0, v[0], v[1], kind, number]
        };
        let mut held = [0; 8];
        assert_eq!(decode(event(1, 1, 0), &mut held), Some(Pad::Accept));
        assert_eq!(decode(event(1, 0x81, 0), &mut held), None);
        assert_eq!(decode(event(30_000, 2, 0), &mut held), Some(Pad::Right));
        assert_eq!(decode(event(31_000, 2, 0), &mut held), None);
        assert_eq!(decode(event(0, 2, 0), &mut held), None);
        assert_eq!(decode(event(-32_000, 2, 7), &mut held), Some(Pad::Up));
    }
}
