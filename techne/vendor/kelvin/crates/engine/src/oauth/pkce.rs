// Port of KiCad 10.0.8 common/oauth/oauth_pkce.cpp.

use crate::project::backup::sha256_hex;
use crate::sch::items::base64_encode;

const TOKEN_CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";

fn random_token(length: usize) -> String {
    let limit = 256 - 256 % TOKEN_CHARS.len();
    let mut token = String::with_capacity(length);
    let mut bytes = [0u8; 64];
    while token.len() < length {
        getrandom::fill(&mut bytes).expect("the operating system provides random bytes");
        for byte in bytes.iter().filter(|byte| (**byte as usize) < limit) {
            if token.len() < length {
                token.push(TOKEN_CHARS[*byte as usize % TOKEN_CHARS.len()] as char);
            }
        }
    }
    token
}

fn base64_url_encode(bytes: &[u8]) -> String {
    base64_encode(bytes).replace('+', "-").replace('/', "_").replace(['=', '\n'], "")
}

pub fn generate_code_verifier() -> String {
    random_token(64)
}

pub fn generate_state() -> String {
    random_token(32)
}

pub fn create_code_challenge(verifier: &str) -> String {
    let hex = sha256_hex(verifier.as_bytes());
    let digest: Vec<u8> = (0..hex.len() / 2).map(|at| u8::from_str_radix(&hex[at * 2..at * 2 + 2], 16).expect("sha256_hex writes hex digits")).collect();
    base64_url_encode(&digest)
}
