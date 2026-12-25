// Port of KiCad 10.0.8 gerbview/rs274_read_XY_and_IJ_coordinates.cpp (ReadInt, ReadDouble), gerbview/rs274x.cpp (GetEndOfBlock, GetNextLine) and common/string_utils.cpp (StrPurge).

pub struct Cursor {
    buf: Vec<u8>,
    pos: usize,
    end: usize,
    next: usize,
    pub line_number: usize,
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

impl Cursor {
    pub fn new(buf: Vec<u8>) -> Self {
        Cursor { buf, pos: 0, end: 0, next: 0, line_number: 0 }
    }

    pub fn single(buf: Vec<u8>) -> Self {
        let length = buf.len();
        Cursor { buf, pos: 0, end: length, next: length, line_number: 0 }
    }

    pub fn fgets(&mut self) -> bool {
        if self.next >= self.buf.len() {
            return false;
        }
        self.pos = self.next;
        self.end = match self.buf[self.pos..].iter().position(|&b| b == b'\n') {
            Some(offset) => self.pos + offset + 1,
            None => self.buf.len(),
        };
        self.next = self.end;
        self.line_number += 1;
        true
    }

    pub fn purge(&mut self) {
        while self.pos < self.end && is_space(self.buf[self.pos]) {
            self.pos += 1;
        }
        while self.end > self.pos && is_space(self.buf[self.end - 1]) {
            self.end -= 1;
        }
    }

    pub fn peek(&self) -> u8 {
        self.peek_at(0)
    }

    pub fn peek_at(&self, offset: usize) -> u8 {
        match self.buf.get(self.pos + offset) {
            Some(&byte) if self.pos + offset < self.end => byte,
            _ => 0,
        }
    }

    pub fn advance(&mut self) {
        if self.pos < self.end {
            self.pos += 1;
        }
    }

    pub fn advance_by(&mut self, count: usize) {
        for _ in 0..count {
            self.advance();
        }
    }

    pub fn rewind(&mut self, count: usize) {
        self.pos = self.pos.saturating_sub(count);
    }

    pub fn take(&mut self) -> u8 {
        let byte = self.peek();
        self.advance();
        byte
    }

    pub fn at_end(&self) -> bool {
        self.pos >= self.end
    }

    pub fn skip_to_end(&mut self) {
        self.pos = self.end;
    }

    pub fn rest(&self) -> &[u8] {
        &self.buf[self.pos.min(self.end)..self.end]
    }

    pub fn starts_with_ignore_case(&self, text: &str) -> bool {
        let rest = self.rest();
        rest.len() >= text.len() && rest[..text.len()].eq_ignore_ascii_case(text.as_bytes())
    }

    pub fn end_of_block(&mut self) -> bool {
        loop {
            while self.pos < self.end {
                if matches!(self.buf[self.pos], b'*' | b'%') {
                    return true;
                }
                self.pos += 1;
            }
            if !self.fgets() {
                return false;
            }
        }
    }

    pub fn next_line(&mut self) -> bool {
        loop {
            match self.peek() {
                b' ' | b'\n' | b'\r' => self.advance(),
                0 => return self.fgets(),
                _ => return true,
            }
        }
    }

    pub fn read_int(&mut self, skip_separator: bool) -> i32 {
        let value = if self.starts_with_ignore_case("0X") {
            self.advance();
            0
        } else {
            let rest = self.rest();
            let mut index = 0;
            while index < rest.len() && is_space(rest[index]) {
                index += 1;
            }
            let negative = index < rest.len() && rest[index] == b'-';
            if index < rest.len() && matches!(rest[index], b'-' | b'+') {
                index += 1;
            }
            let digits_start = index;
            let mut value: i64 = 0;
            while index < rest.len() && rest[index].is_ascii_digit() {
                value = value.saturating_mul(10).saturating_add((rest[index] - b'0') as i64);
                index += 1;
            }
            if index == digits_start {
                0
            } else {
                self.advance_by(index);
                if negative { value.wrapping_neg() as i32 } else { value as i32 }
            }
        };
        self.skip_separator(skip_separator);
        value
    }

    pub fn read_double(&mut self, skip_separator: bool) -> f64 {
        let value = if self.starts_with_ignore_case("0X") {
            self.advance();
            0.0
        } else {
            let (value, end) = {
                let rest = self.rest();
                let skipped = rest.iter().position(|&b| !is_space(b)).unwrap_or(rest.len());
                let line = &rest[skipped..];
                let mut scan = line.to_vec();
                if scan.len() > 1 && (scan[0] == b'+' || scan[0] == b'-') && scan[1] != b'$' {
                    scan[0] = b'0';
                }
                let end = scan.iter().position(|&b| !(b.is_ascii_digit() || b == b'.')).unwrap_or(scan.len());
                (parse_prefix(line), end)
            };
            self.advance_by(end);
            value
        };
        self.skip_separator(skip_separator);
        value
    }

    fn skip_separator(&mut self, skip: bool) {
        let byte = self.peek();
        if (byte == b',' || is_space(byte)) && skip {
            self.advance();
        }
    }
}

pub fn parse_prefix(text: &[u8]) -> f64 {
    let mut index = 0;
    if index < text.len() && matches!(text[index], b'+' | b'-') {
        index += 1;
    }
    let mut digits = 0;
    while index < text.len() && text[index].is_ascii_digit() {
        index += 1;
        digits += 1;
    }
    if index < text.len() && text[index] == b'.' {
        index += 1;
        while index < text.len() && text[index].is_ascii_digit() {
            index += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return 0.0;
    }
    std::str::from_utf8(&text[..index]).ok().and_then(|number| number.parse::<f64>().ok()).unwrap_or(0.0)
}

