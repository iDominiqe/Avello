use super::*;

const PLUM: u32 = 0x62438f;
const PINK: u32 = 0xf760b0;
const AQUA: u32 = 0x7eeaf9;
const PAPER: u32 = 0xfff8ff;
impl Canvas {
    pub(super) fn pixel_heart(&self, x: i32, y: i32, s: i32, color: u32) {
        for (row, bits) in [
            0b0110110, 0b1111111, 0b1111111, 0b0111110, 0b0011100, 0b0001000,
        ]
        .into_iter()
        .enumerate()
        {
            for col in 0..7 {
                if bits & (64 >> col) != 0 {
                    self.fill(R(x + col * s, y + row as i32 * s, s, s), 0, color)
                }
            }
        }
        self.fill(R(x + s, y + s, s, s), 0, 0xffffff);
    }
    pub(super) fn room_clock(&self, mid: i32, cy: i32, time: &SYSTEMTIME, date: &str) {
        let x = mid - 154;
        let y = cy - 163;
        self.fill(R(x + 5, y + 5, 308, 141), 7, PLUM);
        self.fill(R(x, y, 308, 141), 7, PLUM);
        self.fill(R(x + 2, y + 2, 304, 137), 5, PAPER);
        for i in 0..30 {
            self.fill(
                R(x + 4 + i * 10, y + 4, 10, 24),
                0,
                mix(0xffa5d7, 0xa6eaff, i as f32 / 29.0),
            );
        }
        self.pixel_heart(x + 12, y + 10, 2, 0xb03989);
        self.text(
            R(x + 34, y + 3, 165, 25),
            "A V E L L O   .   E X E",
            11,
            0x462968,
            700,
            false,
        );
        for (i, color) in [0xffee95, 0xb2a1ff, 0xff8aca].into_iter().enumerate() {
            self.card(R(x + 247 + i as i32 * 18, y + 9, 14, 14), 2, color, PLUM);
        }
        // Five-by-seven bitmap digits, independent of installed fonts.
        const DIGITS: [[u8; 7]; 10] = [
            [14, 17, 19, 21, 25, 17, 14],
            [4, 12, 4, 4, 4, 4, 14],
            [14, 17, 1, 2, 4, 8, 31],
            [30, 1, 1, 14, 1, 1, 30],
            [2, 6, 10, 18, 31, 2, 2],
            [31, 16, 16, 30, 1, 1, 30],
            [14, 16, 16, 30, 17, 17, 14],
            [31, 1, 2, 4, 8, 8, 8],
            [14, 17, 17, 14, 17, 17, 14],
            [14, 17, 17, 15, 1, 1, 14],
        ];
        let (h, m) = (time.wHour as usize, time.wMinute as usize);
        for (dx, dy, color) in [(3, 3, 0xffa1d0), (-2, -1, AQUA), (0, 0, PLUM)] {
            for (pos, digit) in [(-100, h / 10), (-52, h % 10), (12, m / 10), (60, m % 10)] {
                for (row, bits) in DIGITS[digit].iter().enumerate() {
                    for col in 0..5 {
                        if bits & (16 >> col) != 0 {
                            self.fill(
                                R(mid + pos + col * 8 + dx, y + 40 + row as i32 * 8 + dy, 8, 8),
                                0,
                                color,
                            );
                        }
                    }
                }
            }
            for row in [52, 76] {
                self.fill(R(mid - 4 + dx, y + row + dy, 8, 8), 0, color);
            }
        }
        for sx in [x + 24, x + 262] {
            self.pixel_heart(sx, y + 59, 3, PINK);
        }
        self.text(R(x + 4, y + 104, 300, 28), date, 15, PLUM, 600, true);
    }
    pub(super) fn room_search(&self, r: R, focused: bool) {
        let R(x, y, w, h) = r;
        self.fill(R(x + 4, y + 5, w, h), 8, PLUM);
        self.fill(r, 8, PLUM);
        self.fill(
            R(x + 2, y + 2, w - 4, h - 4),
            6,
            if focused || self.hover == A::HomeSearch {
                AQUA
            } else {
                0xffb4da
            },
        );
        self.fill(R(x + 5, y + 5, w - 10, h - 10), 4, 0xffffff);
    }
    pub(super) fn room_tile(&self, x: i32, y: i32, col: i32, dark: bool, hover: bool) {
        let tint = [0xffa8d4, 0x84e7fa, 0xc7b6ff, 0xffe594, 0x92efd9, 0xffb7da][col as usize % 6];
        self.fill(R(x - 24, y - 2, 54, 54), 5, PLUM);
        self.card(
            R(x - 27, y - 5, 54, 54),
            5,
            if hover { AQUA } else { tint },
            PLUM,
        );
        self.fill(
            R(x - 24, y + 4, 48, 37),
            2,
            if dark { 0x382c56 } else { PAPER },
        );
        for i in 0..3 {
            self.fill(R(x - 22 + 5 * i, y - 2, 3, 3), 0, PLUM);
        }
    }
}
