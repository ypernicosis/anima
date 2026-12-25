// Port of KiCad 10.0.8 pcbnew/python/plugins/kicad_qrcode.py (QR Code Generator for Python, Copyright (c) 2012 Kazuhiko Arase, MIT licence).

pub(super) const MODE_8BIT_BYTE: i64 = 1 << 2;

pub(super) const LEVEL_L: i64 = 1;
pub(super) const LEVEL_M: i64 = 0;
pub(super) const LEVEL_Q: i64 = 3;
pub(super) const LEVEL_H: i64 = 2;

const PAD0: i64 = 0xEC;
const PAD1: i64 = 0x11;

const PATTERN_POSITION_TABLE: [&[usize]; 40] = [
    &[],
    &[6, 18],
    &[6, 22],
    &[6, 26],
    &[6, 30],
    &[6, 34],
    &[6, 22, 38],
    &[6, 24, 42],
    &[6, 26, 46],
    &[6, 28, 50],
    &[6, 30, 54],
    &[6, 32, 58],
    &[6, 34, 62],
    &[6, 26, 46, 66],
    &[6, 26, 48, 70],
    &[6, 26, 50, 74],
    &[6, 30, 54, 78],
    &[6, 30, 56, 82],
    &[6, 30, 58, 86],
    &[6, 34, 62, 90],
    &[6, 28, 50, 72, 94],
    &[6, 26, 50, 74, 98],
    &[6, 30, 54, 78, 102],
    &[6, 28, 54, 80, 106],
    &[6, 32, 58, 84, 110],
    &[6, 30, 58, 86, 114],
    &[6, 34, 62, 90, 118],
    &[6, 26, 50, 74, 98, 122],
    &[6, 30, 54, 78, 102, 126],
    &[6, 26, 52, 78, 104, 130],
    &[6, 30, 56, 82, 108, 134],
    &[6, 34, 60, 86, 112, 138],
    &[6, 30, 58, 86, 114, 142],
    &[6, 34, 62, 90, 118, 146],
    &[6, 30, 54, 78, 102, 126, 150],
    &[6, 24, 50, 76, 102, 128, 154],
    &[6, 28, 54, 80, 106, 132, 158],
    &[6, 32, 58, 84, 110, 136, 162],
    &[6, 26, 54, 82, 110, 138, 166],
    &[6, 30, 58, 86, 114, 142, 170],
];

const MAX_LENGTH: [[[usize; 4]; 4]; 10] = [
    [[41, 25, 17, 10], [34, 20, 14, 8], [27, 16, 11, 7], [17, 10, 7, 4]],
    [[77, 47, 32, 20], [63, 38, 26, 16], [48, 29, 20, 12], [34, 20, 14, 8]],
    [[127, 77, 53, 32], [101, 61, 42, 26], [77, 47, 32, 20], [58, 35, 24, 15]],
    [[187, 114, 78, 48], [149, 90, 62, 38], [111, 67, 46, 28], [82, 50, 34, 21]],
    [[255, 154, 106, 65], [202, 122, 84, 52], [144, 87, 60, 37], [106, 64, 44, 27]],
    [[322, 195, 134, 82], [255, 154, 106, 65], [178, 108, 74, 45], [139, 84, 58, 36]],
    [[370, 224, 154, 95], [293, 178, 122, 75], [207, 125, 86, 53], [154, 93, 64, 39]],
    [[461, 279, 192, 118], [365, 221, 152, 93], [259, 157, 108, 66], [202, 122, 84, 52]],
    [[552, 335, 230, 141], [432, 262, 180, 111], [312, 189, 130, 80], [235, 143, 98, 60]],
    [[652, 395, 271, 167], [513, 311, 213, 131], [364, 221, 151, 93], [288, 174, 119, 74]],
];

pub(super) const MAX_TYPE_NUMBER: usize = MAX_LENGTH.len();

const RS_BLOCK_TABLE: [&[usize]; 40] = [
    &[1, 26, 19],
    &[1, 26, 16],
    &[1, 26, 13],
    &[1, 26, 9],
    &[1, 44, 34],
    &[1, 44, 28],
    &[1, 44, 22],
    &[1, 44, 16],
    &[1, 70, 55],
    &[1, 70, 44],
    &[2, 35, 17],
    &[2, 35, 13],
    &[1, 100, 80],
    &[2, 50, 32],
    &[2, 50, 24],
    &[4, 25, 9],
    &[1, 134, 108],
    &[2, 67, 43],
    &[2, 33, 15, 2, 34, 16],
    &[2, 33, 11, 2, 34, 12],
    &[2, 86, 68],
    &[4, 43, 27],
    &[4, 43, 19],
    &[4, 43, 15],
    &[2, 98, 78],
    &[4, 49, 31],
    &[2, 32, 14, 4, 33, 15],
    &[4, 39, 13, 1, 40, 14],
    &[2, 121, 97],
    &[2, 60, 38, 2, 61, 39],
    &[4, 40, 18, 2, 41, 19],
    &[4, 40, 14, 2, 41, 15],
    &[2, 146, 116],
    &[3, 58, 36, 2, 59, 37],
    &[4, 36, 16, 4, 37, 17],
    &[4, 36, 12, 4, 37, 13],
    &[2, 86, 68, 2, 87, 69],
    &[4, 69, 43, 1, 70, 44],
    &[6, 43, 19, 2, 44, 20],
    &[6, 43, 15, 2, 44, 16],
];

const G15: i64 = (1 << 10) | (1 << 8) | (1 << 5) | (1 << 4) | (1 << 2) | (1 << 1) | 1;
const G18: i64 = (1 << 12) | (1 << 11) | (1 << 10) | (1 << 9) | (1 << 8) | (1 << 5) | (1 << 2) | 1;
const G15_MASK: i64 = (1 << 14) | (1 << 12) | (1 << 10) | (1 << 4) | (1 << 1);

pub(super) fn get_max_length(type_number: usize, error_correct_level: i64) -> usize {
    let e = match error_correct_level {
        LEVEL_L => 0,
        LEVEL_M => 1,
        LEVEL_Q => 2,
        _ => 3,
    };
    MAX_LENGTH[type_number - 1][e][2]
}

struct QrMath {
    exp_table: [i64; 256],
    log_table: [i64; 256],
}

impl QrMath {
    fn new() -> QrMath {
        let mut exp_table = [0i64; 256];
        for i in 0..256 {
            exp_table[i] = if i < 8 { 1 << i } else { exp_table[i - 4] ^ exp_table[i - 5] ^ exp_table[i - 6] ^ exp_table[i - 8] };
        }
        let mut log_table = [0i64; 256];
        for i in 0..255 {
            log_table[exp_table[i] as usize] = i as i64;
        }
        QrMath { exp_table, log_table }
    }

    fn glog(&self, n: i64) -> i64 {
        assert!(n >= 1, "log({n})");
        self.log_table[n as usize]
    }

    fn gexp(&self, n: i64) -> i64 {
        let mut n = n;
        while n < 0 {
            n += 255;
        }
        while n >= 256 {
            n -= 255;
        }
        self.exp_table[n as usize]
    }
}

#[derive(Clone)]
struct Polynomial {
    num: Vec<i64>,
}

impl Polynomial {
    fn new(num: &[i64], shift: usize) -> Polynomial {
        let offset = num.iter().take_while(|&&value| value == 0).count();
        let mut kept = num[offset..].to_vec();
        kept.extend(std::iter::repeat_n(0, shift));
        Polynomial { num: kept }
    }

    fn multiply(&self, e: &Polynomial, math: &QrMath) -> Polynomial {
        let mut num = vec![0i64; self.num.len() + e.num.len() - 1];
        for i in 0..self.num.len() {
            for j in 0..e.num.len() {
                num[i + j] ^= math.gexp(math.glog(self.num[i]) + math.glog(e.num[j]));
            }
        }
        Polynomial::new(&num, 0)
    }

    fn modulo(&self, e: &Polynomial, math: &QrMath) -> Polynomial {
        let mut current = self.clone();
        while current.num.len() >= e.num.len() {
            let ratio = math.glog(current.num[0]) - math.glog(e.num[0]);
            let mut num = current.num.clone();
            for i in 0..e.num.len() {
                num[i] ^= math.gexp(math.glog(e.num[i]) + ratio);
            }
            current = Polynomial::new(&num, 0);
        }
        current
    }
}

fn error_correct_polynomial(error_correct_length: usize, math: &QrMath) -> Polynomial {
    let mut a = Polynomial::new(&[1], 0);
    for i in 0..error_correct_length {
        a = a.multiply(&Polynomial::new(&[1, math.gexp(i as i64)], 0), math);
    }
    a
}

#[derive(Clone, Copy)]
struct RsBlock {
    total_count: usize,
    data_count: usize,
}

fn rs_blocks(type_number: usize, error_correct_level: i64) -> Vec<RsBlock> {
    let slot = match error_correct_level {
        LEVEL_L => 0,
        LEVEL_M => 1,
        LEVEL_Q => 2,
        _ => 3,
    };
    let table = RS_BLOCK_TABLE[(type_number - 1) * 4 + slot];
    let mut blocks = Vec::new();
    for entry in table.chunks(3) {
        for _ in 0..entry[0] {
            blocks.push(RsBlock { total_count: entry[1], data_count: entry[2] });
        }
    }
    blocks
}

struct BitBuffer {
    buffer: Vec<i64>,
    length: usize,
}

impl BitBuffer {
    fn new() -> BitBuffer {
        BitBuffer { buffer: vec![0; 32], length: 0 }
    }

    fn put_bit(&mut self, bit: bool) {
        if self.length == self.buffer.len() * 8 {
            self.buffer.extend(std::iter::repeat_n(0, 32));
        }
        if bit {
            self.buffer[self.length / 8] |= 0x80 >> (self.length % 8);
        }
        self.length += 1;
    }

    fn put(&mut self, num: i64, length: usize) {
        for i in 0..length {
            self.put_bit(((num >> (length - i - 1)) & 1) == 1);
        }
    }
}

fn bch_digit(data: i64) -> i64 {
    let mut data = data;
    let mut digit = 0;
    while data != 0 {
        digit += 1;
        data >>= 1;
    }
    digit
}

fn bch_type_info(data: i64) -> i64 {
    let mut d = data << 10;
    while bch_digit(d) - bch_digit(G15) >= 0 {
        d ^= G15 << (bch_digit(d) - bch_digit(G15));
    }
    ((data << 10) | d) ^ G15_MASK
}

fn bch_type_number(data: i64) -> i64 {
    let mut d = data << 12;
    while bch_digit(d) - bch_digit(G18) >= 0 {
        d ^= G18 << (bch_digit(d) - bch_digit(G18));
    }
    (data << 12) | d
}

fn mask_function(mask_pattern: i64, i: i64, j: i64) -> bool {
    match mask_pattern {
        0 => (i + j) % 2 == 0,
        1 => i % 2 == 0,
        2 => j % 3 == 0,
        3 => (i + j) % 3 == 0,
        4 => (i / 2 + j / 3) % 2 == 0,
        5 => (i * j) % 2 + (i * j) % 3 == 0,
        6 => ((i * j) % 2 + (i * j) % 3) % 2 == 0,
        _ => ((i * j) % 3 + (i + j) % 2) % 2 == 0,
    }
}

pub(super) fn string_to_bytes(text: &str) -> Vec<u8> {
    text.chars().map(|c| (c as u32 & 0xff) as u8).collect()
}

pub(super) struct QrCode {
    type_number: usize,
    error_correct_level: i64,
    data: Vec<u8>,
    pub(super) modules: Vec<Vec<Option<bool>>>,
    module_count: usize,
    math: QrMath,
}

impl QrCode {
    pub(super) fn new(type_number: usize, error_correct_level: i64, text: &str) -> QrCode {
        QrCode { type_number, error_correct_level, data: string_to_bytes(text), modules: Vec::new(), module_count: 0, math: QrMath::new() }
    }

    pub(super) fn minimum(text: &str, error_correct_level: i64) -> Result<QrCode, String> {
        let mut qr = QrCode::new(1, error_correct_level, text);
        let length = qr.data.len();
        for type_number in 1..=MAX_TYPE_NUMBER {
            if length <= get_max_length(type_number, error_correct_level) {
                qr.type_number = type_number;
                break;
            }
        }
        qr.make()?;
        Ok(qr)
    }

    pub(super) fn make(&mut self) -> Result<(), String> {
        let best = self.best_mask_pattern()?;
        self.make_with(false, best)
    }

    fn best_mask_pattern(&mut self) -> Result<i64, String> {
        let mut min_lost_point = 0;
        let mut pattern = 0;
        for i in 0..8 {
            self.make_with(true, i)?;
            let lost_point = self.lost_point();
            if i == 0 || min_lost_point > lost_point {
                min_lost_point = lost_point;
                pattern = i;
            }
        }
        Ok(pattern)
    }

    fn make_with(&mut self, test: bool, mask_pattern: i64) -> Result<(), String> {
        self.module_count = self.type_number * 4 + 17;
        self.modules = vec![vec![None; self.module_count]; self.module_count];
        self.setup_position_probe_pattern(0, 0);
        self.setup_position_probe_pattern(self.module_count as i64 - 7, 0);
        self.setup_position_probe_pattern(0, self.module_count as i64 - 7);
        self.setup_position_adjust_pattern();
        self.setup_timing_pattern();
        self.setup_type_info(test, mask_pattern);
        if self.type_number >= 7 {
            self.setup_type_number(test);
        }
        let data = self.create_data()?;
        self.map_data(&data, mask_pattern);
        Ok(())
    }

    fn map_data(&mut self, data: &[i64], mask_pattern: i64) {
        let count = self.module_count as i64;
        let mut rows: Vec<i64> = (0..count).collect();
        let cols: Vec<i64> = (1..count).rev().step_by(2).map(|col| if col <= 6 { col - 1 } else { col }).collect();
        let mut byte_index = 0;
        let mut bit_index = 7;
        for col in cols {
            rows.reverse();
            for &row in &rows {
                for c in 0..2 {
                    if self.modules[row as usize][(col - c) as usize].is_none() {
                        let mut dark = false;
                        if byte_index < data.len() {
                            dark = ((data[byte_index] >> bit_index) & 1) == 1;
                        }
                        if mask_function(mask_pattern, row, col - c) {
                            dark = !dark;
                        }
                        self.modules[row as usize][(col - c) as usize] = Some(dark);
                        bit_index -= 1;
                        if bit_index == -1 {
                            byte_index += 1;
                            bit_index = 7;
                        }
                    }
                }
            }
        }
    }

    fn setup_position_adjust_pattern(&mut self) {
        for &row in PATTERN_POSITION_TABLE[self.type_number - 1] {
            for &col in PATTERN_POSITION_TABLE[self.type_number - 1] {
                if self.modules[row][col].is_some() {
                    continue;
                }
                for r in -2i64..3 {
                    for c in -2i64..3 {
                        self.modules[(row as i64 + r) as usize][(col as i64 + c) as usize] = Some(r == -2 || r == 2 || c == -2 || c == 2 || (r == 0 && c == 0));
                    }
                }
            }
        }
    }

    fn setup_position_probe_pattern(&mut self, row: i64, col: i64) {
        let count = self.module_count as i64;
        for r in -1i64..8 {
            for c in -1i64..8 {
                if row + r <= -1 || count <= row + r || col + c <= -1 || count <= col + c {
                    continue;
                }
                self.modules[(row + r) as usize][(col + c) as usize] =
                    Some(((0..=6).contains(&r) && (c == 0 || c == 6)) || ((0..=6).contains(&c) && (r == 0 || r == 6)) || ((2..=4).contains(&r) && (2..=4).contains(&c)));
            }
        }
    }

    fn setup_timing_pattern(&mut self) {
        for r in 8..self.module_count - 8 {
            if self.modules[r][6].is_none() {
                self.modules[r][6] = Some(r % 2 == 0);
            }
        }
        for c in 8..self.module_count - 8 {
            if self.modules[6][c].is_none() {
                self.modules[6][c] = Some(c % 2 == 0);
            }
        }
    }

    fn setup_type_number(&mut self, test: bool) {
        let bits = bch_type_number(self.type_number as i64);
        let count = self.module_count;
        for i in 0..18usize {
            let value = !test && ((bits >> i) & 1) == 1;
            self.modules[i / 3][i % 3 + count - 8 - 3] = Some(value);
        }
        for i in 0..18usize {
            let value = !test && ((bits >> i) & 1) == 1;
            self.modules[i % 3 + count - 8 - 3][i / 3] = Some(value);
        }
    }

    fn setup_type_info(&mut self, test: bool, mask_pattern: i64) {
        let data = (self.error_correct_level << 3) | mask_pattern;
        let bits = bch_type_info(data);
        let count = self.module_count;
        for i in 0..15usize {
            let module = !test && ((bits >> i) & 1) == 1;
            if i < 6 {
                self.modules[i][8] = Some(module);
            } else if i < 8 {
                self.modules[i + 1][8] = Some(module);
            } else {
                self.modules[count - 15 + i][8] = Some(module);
            }
        }
        for i in 0..15usize {
            let module = !test && ((bits >> i) & 1) == 1;
            if i < 8 {
                self.modules[8][count - i - 1] = Some(module);
            } else if i < 9 {
                self.modules[8][15 - i - 1 + 1] = Some(module);
            } else {
                self.modules[8][15 - i - 1] = Some(module);
            }
        }
        self.modules[count - 8][8] = Some(!test);
    }

    fn create_data(&self) -> Result<Vec<i64>, String> {
        let blocks = rs_blocks(self.type_number, self.error_correct_level);
        let mut buffer = BitBuffer::new();
        buffer.put(MODE_8BIT_BYTE, 4);
        buffer.put(self.data.len() as i64, length_in_bits(self.type_number)?);
        for &byte in &self.data {
            buffer.put(i64::from(byte), 8);
        }
        let total_data_count: usize = blocks.iter().map(|block| block.data_count).sum();
        if buffer.length > total_data_count * 8 {
            return Err(format!("code length overflow. ({} > {})", buffer.length, total_data_count * 8));
        }
        if buffer.length + 4 <= total_data_count * 8 {
            buffer.put(0, 4);
        }
        while buffer.length % 8 != 0 {
            buffer.put_bit(false);
        }
        loop {
            if buffer.length >= total_data_count * 8 {
                break;
            }
            buffer.put(PAD0, 8);
            if buffer.length >= total_data_count * 8 {
                break;
            }
            buffer.put(PAD1, 8);
        }
        Ok(self.create_bytes(&buffer, &blocks))
    }

    fn create_bytes(&self, buffer: &BitBuffer, blocks: &[RsBlock]) -> Vec<i64> {
        let mut offset = 0;
        let mut max_dc_count = 0;
        let mut max_ec_count = 0;
        let mut dcdata: Vec<Vec<i64>> = Vec::new();
        let mut ecdata: Vec<Vec<i64>> = Vec::new();
        for block in blocks {
            let dc_count = block.data_count;
            let ec_count = block.total_count - dc_count;
            max_dc_count = max_dc_count.max(dc_count);
            max_ec_count = max_ec_count.max(ec_count);
            let dc: Vec<i64> = (0..dc_count).map(|i| 0xff & buffer.buffer[i + offset]).collect();
            offset += dc_count;
            let rs_poly = error_correct_polynomial(ec_count, &self.math);
            let raw_poly = Polynomial::new(&dc, rs_poly.num.len() - 1);
            let mod_poly = raw_poly.modulo(&rs_poly, &self.math);
            let ec_length = rs_poly.num.len() - 1;
            let ec = (0..ec_length)
                .map(|i| {
                    let mod_index = i as i64 + mod_poly.num.len() as i64 - ec_length as i64;
                    if mod_index >= 0 { mod_poly.num[mod_index as usize] } else { 0 }
                })
                .collect();
            dcdata.push(dc);
            ecdata.push(ec);
        }
        let mut data = Vec::new();
        for i in 0..max_dc_count {
            for dc in &dcdata {
                if i < dc.len() {
                    data.push(dc[i]);
                }
            }
        }
        for i in 0..max_ec_count {
            for ec in &ecdata {
                if i < ec.len() {
                    data.push(ec[i]);
                }
            }
        }
        data
    }

    fn is_dark(&self, row: usize, col: usize) -> bool {
        self.modules[row][col].unwrap_or(false)
    }

    fn lost_point(&self) -> i64 {
        let count = self.module_count;
        let mut lost_point = 0;
        for row in 0..count {
            for col in 0..count {
                let mut same_count = 0;
                let dark = self.is_dark(row, col);
                for r in -1i64..2 {
                    if row as i64 + r < 0 || count as i64 <= row as i64 + r {
                        continue;
                    }
                    for c in -1i64..2 {
                        if col as i64 + c < 0 || count as i64 <= col as i64 + c {
                            continue;
                        }
                        if r == 0 && c == 0 {
                            continue;
                        }
                        if dark == self.is_dark((row as i64 + r) as usize, (col as i64 + c) as usize) {
                            same_count += 1;
                        }
                    }
                }
                if same_count > 5 {
                    lost_point += 3 + same_count - 5;
                }
            }
        }
        for row in 0..count - 1 {
            for col in 0..count - 1 {
                let dark_count = [(row, col), (row + 1, col), (row, col + 1), (row + 1, col + 1)].iter().filter(|&&(r, c)| self.is_dark(r, c)).count();
                if dark_count == 0 || dark_count == 4 {
                    lost_point += 3;
                }
            }
        }
        for row in 0..count {
            for col in 0..count - 6 {
                if self.is_dark(row, col)
                    && !self.is_dark(row, col + 1)
                    && self.is_dark(row, col + 2)
                    && self.is_dark(row, col + 3)
                    && self.is_dark(row, col + 4)
                    && !self.is_dark(row, col + 5)
                    && self.is_dark(row, col + 6)
                {
                    lost_point += 40;
                }
            }
        }
        for col in 0..count {
            for row in 0..count - 6 {
                if self.is_dark(row, col)
                    && !self.is_dark(row + 1, col)
                    && self.is_dark(row + 2, col)
                    && self.is_dark(row + 3, col)
                    && self.is_dark(row + 4, col)
                    && !self.is_dark(row + 5, col)
                    && self.is_dark(row + 6, col)
                {
                    lost_point += 40;
                }
            }
        }
        let mut dark_count = 0i64;
        for col in 0..count {
            for row in 0..count {
                if self.is_dark(row, col) {
                    dark_count += 1;
                }
            }
        }
        let count = count as i64;
        let ratio = (100 * dark_count / count / count - 50).abs() / 5;
        lost_point + ratio * 10
    }
}

fn length_in_bits(type_number: usize) -> Result<usize, String> {
    if (1..10).contains(&type_number) {
        Ok(8)
    } else if type_number < 27 {
        Ok(16)
    } else if type_number < 41 {
        Ok(16)
    } else {
        Err(format!("type:{type_number}"))
    }
}
