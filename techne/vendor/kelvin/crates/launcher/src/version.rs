use std::cmp::Ordering;

pub fn valid_version(text: &str) -> bool {
    let (release, preview) = match text.split_once('-') {
        Some((release, preview)) => (release, Some(preview)),
        None => (text, None),
    };
    let number = |part: &str| (1..=9).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit()) && (part == "0" || !part.starts_with('0'));
    let word = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    text.len() <= 40 && release.split('.').count() == 3 && release.split('.').all(number) && preview.is_none_or(|preview| preview.split('.').all(word))
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    Number(u64),
    Word(String),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Version {
    numbers: [u64; 3],
    preview: Vec<Part>,
}

impl Version {
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.strip_prefix('v').unwrap_or(text);
        if !valid_version(text) {
            return None;
        }
        let (release, preview) = match text.split_once('-') {
            Some((release, preview)) => (release, preview.split('.').map(|part| part.parse().map_or_else(|_| Part::Word(part.to_owned()), Part::Number)).collect()),
            None => (text, Vec::new()),
        };
        let numbers = release.split('.').map(str::parse).collect::<Result<Vec<u64>, _>>().ok()?;
        Some(Version { numbers: numbers.try_into().ok()?, preview })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.numbers.cmp(&other.numbers).then_with(|| match (self.preview.is_empty(), other.preview.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => self.preview.cmp(&other.preview),
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use super::valid_version;

    #[test]
    fn only_a_plain_three_number_version_with_an_optional_preview_can_name_a_folder() {
        for good in ["0.2.1", "10.20.30", "1.0.0-rc.1", "1.0.0-beta-2"] {
            assert!(valid_version(good), "{good}");
        }
        for bad in ["", "1.2", "1.2.3.4", "01.2.3", "1.2.3+build", "1.2.3-rc.1+build", "1.2.3-", "1.2.3-a..b", "../../x", "1.2.3/..", "1.2.3-a/b", "1.2.3-é", "1.2.3\n", " 1.2.3", "v1.2.3", "1.2.3-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "1234567890.1.1"] {
            assert!(!valid_version(bad), "{bad:?}");
        }
    }
}
