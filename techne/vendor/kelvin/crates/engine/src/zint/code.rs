// Port of zint 2.15.0.9 backend/code.c (Code 39 with option_2 = 0).

use super::bar_tables::C39_TABLE;
use super::common::Symbol;
use super::{error, ZintError};

const SILVER: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-. $/+%abcd";

pub fn code39(symbol: &mut Symbol, source: &[u8]) -> Result<(), ZintError> {
    let length = source.len();
    if length > 86 {
        return Err(error(323, format!("Input length {length} too long (maximum 86)")));
    }
    let upper: Vec<u8> = source.iter().map(|&c| if c.is_ascii_lowercase() { c & 0x5F } else { c }).collect();
    let mut posns = Vec::with_capacity(length);
    for (i, c) in upper.iter().enumerate() {
        match SILVER[..43].iter().position(|s| s == c) {
            Some(posn) => posns.push(posn),
            None => {
                return Err(error(
                    324,
                    format!("Invalid character at position {} in input (alphanumerics, space and \"-.$/+%\" only)", i + 1),
                ))
            }
        }
    }
    let mut dest = String::from(C39_TABLE[43]);
    for &posn in &posns {
        dest.push_str(C39_TABLE[posn]);
    }
    dest.push_str(&C39_TABLE[43][..9]);
    symbol.expand(dest.as_bytes());
    symbol.set_height(0.0, 50.0);
    Ok(())
}
