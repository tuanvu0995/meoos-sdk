//! A QR code (ISO/IEC 18004) of a short text, such as an address to open on a phone: byte mode, error
//! correction level L, versions 1 to 5 (each one block, at most 106 bytes), mask 0. Tested on the host by
//! `tools/test_share.rs`.

use alloc::vec::Vec;

/// Data and error correction codewords of versions 1 to 5 at level L.
const SIZES: [(usize, usize); 5] = [(19, 7), (34, 10), (55, 15), (80, 20), (108, 26)];

pub struct Code {
    pub size: usize,
    dark: Vec<bool>,
}

impl Code {
    /// Is the module at column `x`, row `y` dark?
    pub fn get(&self, x: usize, y: usize) -> bool {
        self.dark[y * self.size + x]
    }
}

fn mul(a: u8, b: u8) -> u8 {
    let mut r = 0u16;
    for i in (0..8).rev() {
        r = (r << 1) ^ ((r >> 7) * 0x11d);
        if b >> i & 1 != 0 {
            r ^= a as u16;
        }
    }
    r as u8
}

/// The Reed-Solomon remainder of `data` with `n` check bytes.
fn check_bytes(data: &[u8], n: usize) -> Vec<u8> {
    // the generator polynomial, highest power first, without its leading 1
    let mut gen = alloc::vec![0u8; n];
    gen[n - 1] = 1;
    let mut root = 1u8;
    for _ in 0..n {
        for j in 0..n {
            gen[j] = mul(gen[j], root) ^ gen.get(j + 1).copied().unwrap_or(0);
        }
        root = mul(root, 2);
    }
    let mut rem = alloc::vec![0u8; n];
    for &b in data {
        let factor = b ^ rem.remove(0);
        rem.push(0);
        for (r, &g) in rem.iter_mut().zip(&gen) {
            *r ^= mul(g, factor);
        }
    }
    rem
}

struct Grid {
    size: usize,
    dark: Vec<bool>,
    fixed: Vec<bool>,
}

impl Grid {
    fn set(&mut self, x: usize, y: usize, dark: bool) {
        self.dark[y * self.size + x] = dark;
        self.fixed[y * self.size + x] = true;
    }

    /// A finder pattern with its separator, or an alignment pattern: rings around (cx, cy).
    fn rings(&mut self, cx: i32, cy: i32, reach: i32, light: &[i32]) {
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (x, y) = (cx + dx, cy + dy);
                if x >= 0 && y >= 0 && (x as usize) < self.size && (y as usize) < self.size {
                    self.set(x as usize, y as usize, !light.contains(&dx.abs().max(dy.abs())));
                }
            }
        }
    }
}

pub fn encode(text: &[u8]) -> Option<Code> {
    // mode (4 bits), length (8 bits), the bytes, the end (4 bits): two bytes beside the text
    let at = SIZES.iter().position(|&(data, _)| text.len() + 2 <= data)?;
    let (version, (data_len, ec_len)) = (at + 1, SIZES[at]);
    let mut data = Vec::with_capacity(data_len);
    let mut carry = 0x40 | (text.len() >> 4) as u8;
    let mut low = (text.len() & 15) as u8;
    for &b in text {
        data.push(carry);
        carry = low << 4 | b >> 4;
        low = b & 15;
    }
    data.push(carry);
    data.push(low << 4);
    for i in 0.. {
        if data.len() >= data_len {
            break;
        }
        data.push(if i % 2 == 0 { 0xec } else { 0x11 });
    }
    let check = check_bytes(&data, ec_len);
    data.extend_from_slice(&check);

    let size = 17 + 4 * version;
    let mut g = Grid { size, dark: alloc::vec![false; size * size], fixed: alloc::vec![false; size * size] };
    for i in 8..size - 8 {
        g.set(i, 6, i % 2 == 0);
        g.set(6, i, i % 2 == 0);
    }
    let far = size as i32 - 4;
    for (x, y) in [(3, 3), (far, 3), (3, far)] {
        g.rings(x, y, 4, &[2, 4]);
    }
    if version > 1 {
        let c = size as i32 - 7;
        g.rings(c, c, 2, &[1]);
    }
    // format information: level L, mask 0, with its own check bits (the standard's table gives 0x77c4)
    let format: u32 = 0x77c4;
    let bit = |i: u32| format >> i & 1 != 0;
    for i in 0..6 {
        g.set(8, i, bit(i as u32));
    }
    g.set(8, 7, bit(6));
    g.set(8, 8, bit(7));
    g.set(7, 8, bit(8));
    for i in 9..15 {
        g.set(14 - i, 8, bit(i as u32));
    }
    for i in 0..8 {
        g.set(size - 1 - i, 8, bit(i as u32));
    }
    for i in 8..15 {
        g.set(8, size - 15 + i, bit(i as u32));
    }
    g.set(8, size - 8, true);

    // the codewords go up and down in columns two wide, from the right
    let mut n = 0;
    let mut right = size - 1;
    let mut up = true;
    loop {
        if right == 6 {
            right = 5; // the column of the timing pattern
        }
        for k in 0..size {
            let y = if up { size - 1 - k } else { k };
            for x in [right, right - 1] {
                if g.fixed[y * size + x] {
                    continue;
                }
                let dark = n < data.len() * 8 && data[n / 8] >> (7 - n % 8) & 1 != 0;
                g.dark[y * size + x] = dark ^ ((x + y) % 2 == 0);
                n += 1;
            }
        }
        up = !up;
        if right < 2 {
            break;
        }
        right -= 2;
    }
    Some(Code { size, dark: g.dark })
}
