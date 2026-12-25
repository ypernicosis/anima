// Port of KiCad 10.0.8 plugins/3d/vrml/wrlproc.cpp.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrlVersion {
    V1,
    V2,
    Invalid,
}

pub struct WrlProc<'a> {
    data: &'a [u8],
    next: usize,
    version: WrlVersion,
    eof: bool,
    buf: Vec<u8>,
    pos: usize,
    badchars: &'static [u8],
}

fn blank(byte: u8) -> bool {
    (byte as i8) <= 0x20
}

impl<'a> WrlProc<'a> {
    pub fn new(data: &'a [u8]) -> WrlProc<'a> {
        let mut proc = WrlProc { data, next: 0, version: WrlVersion::Invalid, eof: false, buf: Vec::new(), pos: 0, badchars: b"" };
        proc.get_line();
        if proc.eof {
            return proc;
        }
        if proc.buf.starts_with(b"#VRML V1.0 ascii") {
            proc.version = WrlVersion::V1;
            proc.badchars = b"\"'\\{}+.";
        } else if proc.buf.starts_with(b"#VRML V2.0 utf8") {
            proc.version = WrlVersion::V2;
            proc.badchars = b"'\"#,.[]\\{}";
        } else {
            proc.buf.clear();
            proc.eof = true;
        }
        proc
    }

    pub fn version(&self) -> WrlVersion {
        self.version
    }

    pub fn eof(&self) -> bool {
        self.eof
    }

    fn get_line(&mut self) {
        if self.next >= self.data.len() {
            self.eof = true;
            self.buf.clear();
            return;
        }
        let rest = &self.data[self.next..];
        let end = rest.iter().position(|&b| b == b'\n').map_or(rest.len(), |i| i + 1);
        self.buf = rest[..end].to_vec();
        self.pos = 0;
        self.next += end;
    }

    fn get_raw_line(&mut self) -> bool {
        if self.pos >= self.buf.len() {
            self.buf.clear();
        }
        if !self.buf.is_empty() {
            return true;
        }
        if self.eof {
            return false;
        }
        self.get_line();
        if self.eof && self.buf.is_empty() {
            return false;
        }
        while matches!(self.buf.last(), Some(b'\r' | b'\n')) {
            self.buf.pop();
        }
        if self.version == WrlVersion::V1 && self.buf.iter().any(|&b| b & 0x80 != 0) {
            return false;
        }
        true
    }

    pub fn eat_space(&mut self) -> bool {
        if self.pos >= self.buf.len() {
            self.buf.clear();
        }
        loop {
            while self.buf.is_empty() && !self.eof {
                self.get_raw_line();
            }
            if self.buf.is_empty() {
                return false;
            }
            while self.pos < self.buf.len() && blank(self.buf[self.pos]) {
                self.pos += 1;
            }
            if self.pos == self.buf.len() || self.buf[self.pos] == b'#' {
                self.buf.clear();
                continue;
            }
            return true;
        }
    }

    fn current(&self) -> u8 {
        self.buf[self.pos]
    }

    fn skip_comments(&mut self) -> bool {
        loop {
            if !self.eat_space() {
                return false;
            }
            if self.current() == b'#' {
                self.buf.clear();
            } else {
                return true;
            }
        }
    }

    pub fn read_glob(&mut self) -> Option<String> {
        if !self.skip_comments() {
            return None;
        }
        let mut glob = Vec::new();
        while self.pos < self.buf.len() && !blank(self.current()) {
            match self.current() {
                b',' => {
                    self.pos += 1;
                    break;
                }
                b'{' | b'}' | b'[' | b']' => break,
                byte => {
                    glob.push(byte);
                    self.pos += 1;
                }
            }
        }
        Some(String::from_utf8_lossy(&glob).into_owned())
    }

    pub fn read_name(&mut self) -> Option<String> {
        if !self.skip_comments() {
            return None;
        }
        let mut name = Vec::new();
        while self.pos < self.buf.len() && !blank(self.current()) {
            let byte = self.current();
            if matches!(byte, b'[' | b'{' | b']' | b'}' | b'.' | b'#' | b',') {
                return (!name.is_empty()).then(|| String::from_utf8_lossy(&name).into_owned());
            }
            if self.badchars.contains(&byte) || (name.is_empty() && byte.is_ascii_digit()) {
                return None;
            }
            name.push(byte);
            self.pos += 1;
        }
        Some(String::from_utf8_lossy(&name).into_owned())
    }

    fn discard(&mut self, open: u8, close: u8, other: [u8; 2]) -> bool {
        if !self.eat_space() || self.current() != open {
            return false;
        }
        self.pos += 1;
        let mut level = 1;
        while level > 0 {
            if !self.eat_space() {
                return false;
            }
            let byte = self.current();
            if byte == b'#' {
                self.pos = 0;
                self.buf.clear();
                continue;
            }
            if byte == open {
                self.pos += 1;
                level += 1;
                continue;
            }
            if byte == close {
                self.pos += 1;
                level -= 1;
                continue;
            }
            if other.contains(&byte) {
                self.pos += 1;
                continue;
            }
            if byte == b'"' && self.read_string().is_none() {
                return false;
            }
            if self.read_glob().is_none() {
                return false;
            }
        }
        true
    }

    pub fn discard_node(&mut self) -> bool {
        self.discard(b'{', b'}', [b']', b'['])
    }

    pub fn discard_list(&mut self) -> bool {
        self.discard(b'[', b']', [b'}', b'{']);
        false
    }

    pub fn read_string(&mut self) -> Option<String> {
        if !self.skip_comments() {
            return None;
        }
        if self.version == WrlVersion::V2 && self.current() != b'"' {
            return None;
        }
        if self.current() != b'"' {
            return self.read_glob();
        }
        let mut text = Vec::new();
        let mut escape = false;
        loop {
            self.pos += 1;
            if self.pos >= self.buf.len() {
                text.push(b'\n');
                if !self.get_raw_line() {
                    return None;
                }
            }
            match self.current() {
                b'\\' => {
                    if escape {
                        text.push(b'\n');
                        escape = false;
                    } else {
                        escape = true;
                    }
                    continue;
                }
                b'"' if !escape => break,
                b'"' => text.push(b'"'),
                byte => text.push(byte),
            }
            escape = false;
        }
        self.pos += 1;
        Some(String::from_utf8_lossy(&text).into_owned())
    }

    pub fn read_sf_bool(&mut self) -> Option<bool> {
        if !self.eat_space() {
            return None;
        }
        match self.read_glob()?.as_str() {
            "0" | "FALSE" => Some(false),
            "1" | "TRUE" => Some(true),
            _ => None,
        }
    }

    pub fn read_sf_float(&mut self) -> Option<f32> {
        if !self.skip_comments() {
            return None;
        }
        parse_float(&self.read_glob()?)
    }

    pub fn read_sf_int(&mut self) -> Option<i32> {
        if !self.skip_comments() {
            return None;
        }
        let glob = self.read_glob()?;
        if glob.contains("0x") {
            return Some(parse_hex(&glob));
        }
        glob.parse::<i32>().ok()
    }

    pub fn read_sf_rotation(&mut self) -> Option<[f32; 4]> {
        if !self.skip_comments() {
            return None;
        }
        let mut rotation = [0.0; 4];
        for value in &mut rotation {
            *value = parse_float(&self.read_glob()?)?;
        }
        Some(rotation)
    }

    pub fn read_sf_vec3f(&mut self) -> Option<[f32; 3]> {
        if !self.skip_comments() {
            return None;
        }
        let mut vector = [0.0; 3];
        for value in &mut vector {
            let glob = self.read_glob()?;
            self.pop_comma()?;
            *value = parse_float(&glob)?;
        }
        Some(vector)
    }

    fn pop_comma(&mut self) -> Option<()> {
        if !self.eat_space() {
            return None;
        }
        if self.current() == b',' {
            self.pop();
        }
        Some(())
    }

    pub fn read_mf_string(&mut self) -> Option<Vec<String>> {
        if !self.skip_comments() {
            return None;
        }
        if self.current() != b'[' {
            let text = self.read_string()?;
            if self.pos >= self.buf.len() && !self.eat_space() {
                return None;
            }
            if self.current() == b',' {
                self.pop();
            }
            return Some(vec![text]);
        }
        self.pos += 1;
        let mut list = Vec::new();
        loop {
            list.push(self.read_string()?);
            self.pop_comma()?;
            if !self.eat_space() {
                return None;
            }
            if self.current() == b']' {
                break;
            }
        }
        self.pos += 1;
        Some(list)
    }

    fn read_mf<T>(&mut self, read: fn(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        if !self.skip_comments() {
            return None;
        }
        if self.current() != b'[' {
            let value = read(self)?;
            self.pop_comma()?;
            return Some(vec![value]);
        }
        self.pos += 1;
        let mut list = Vec::new();
        loop {
            if !self.eat_space() {
                return None;
            }
            if self.current() == b']' {
                break;
            }
            list.push(read(self)?);
            if !self.eat_space() {
                return None;
            }
            if self.current() == b']' {
                break;
            }
            if self.current() == b',' {
                self.pop();
            }
        }
        self.pos += 1;
        Some(list)
    }

    pub fn read_mf_int(&mut self) -> Option<Vec<i32>> {
        self.read_mf(Self::read_sf_int)
    }

    pub fn read_mf_vec3f(&mut self) -> Option<Vec<[f32; 3]>> {
        self.read_mf(Self::read_sf_vec3f)
    }

    pub fn peek(&mut self) -> u8 {
        if !self.eat_space() {
            return 0;
        }
        self.current()
    }

    pub fn pop(&mut self) {
        if self.pos < self.buf.len() {
            self.pos += 1;
        }
    }
}

fn parse_float(text: &str) -> Option<f32> {
    let valid = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E'));
    if !valid {
        return None;
    }
    text.parse::<f32>().ok()
}

fn parse_hex(text: &str) -> i32 {
    let digits = text.trim_start_matches(['+', '-']);
    let digits = digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X")).unwrap_or(digits);
    let end = digits.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(digits.len());
    u32::from_str_radix(&digits[..end], 16).map_or(0, |value| value as i32)
}
