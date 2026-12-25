use super::{writer, Cache, CacheError, Key, Kind};

const SIDE_LIMIT: u32 = 16_384;
const HEAD_BYTES: usize = 24;

#[derive(Debug, PartialEq, Eq)]
pub struct Picture {
    pub size: [u32; 2],
    pub points: [u32; 2],
    pub adapter: u64,
    pub rgba: Vec<u8>,
}

pub fn key(inputs: &[(&str, &[u8])]) -> Key {
    inputs.iter().fold(Key::builder(Kind::FirstPicture).number(inputs.len() as u64), |builder, (name, bytes)| builder.bytes(name.as_bytes()).bytes(bytes)).finish()
}

fn encode(picture: &Picture) -> Vec<u8> {
    let mut payload = Vec::with_capacity(HEAD_BYTES + picture.rgba.len());
    for side in picture.size.iter().chain(&picture.points) {
        payload.extend_from_slice(&side.to_le_bytes());
    }
    payload.extend_from_slice(&picture.adapter.to_le_bytes());
    payload.extend_from_slice(&picture.rgba);
    payload
}

fn decode(payload: &[u8]) -> Result<Picture, CacheError> {
    let (head, rgba) = payload.split_at_checked(HEAD_BYTES).ok_or(CacheError::Damaged("picture head"))?;
    let side = |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().expect("four bytes"));
    let size = [side(0), side(4)];
    let points = [side(8), side(12)];
    let adapter = u64::from_le_bytes(head[16..24].try_into().expect("eight bytes"));
    if size.iter().chain(&points).any(|&side| side == 0 || side > SIDE_LIMIT) || rgba.len() as u64 != u64::from(size[0]) * u64::from(size[1]) * 4 {
        return Err(CacheError::Damaged("picture size"));
    }
    Ok(Picture { size, points, adapter, rgba: rgba.to_vec() })
}

pub fn load(cache: &Cache, key: &Key) -> Result<Picture, CacheError> {
    cache.get(Kind::FirstPicture, key).and_then(|entry| decode(entry.payload()))
}

pub fn store(cache: Cache, key: Key, picture: Picture) {
    writer::store(cache, Kind::FirstPicture, key, move || encode(&picture));
}
