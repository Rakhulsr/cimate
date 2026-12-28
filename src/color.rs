use crate::{Error, Result};

pub type Rgb = [u8; 3];

pub fn parse_hex(text: &str) -> Result<Rgb> {
    let invalid = || Error::InvalidColor(text.to_owned());
    let digits = text.strip_prefix('#').unwrap_or(text);
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let value = u32::from_str_radix(digits, 16).map_err(|_| invalid())?;
    let [_, red, green, blue] = value.to_be_bytes();
    Ok([red, green, blue])
}

pub fn luminance([red, green, blue]: Rgb) -> u8 {
    let weighted = u32::from(red) * 2126 + u32::from(green) * 7152 + u32::from(blue) * 722;
    (weighted / 10_000) as u8
}

pub fn scale(color: Rgb, factor: f32) -> Rgb {
    color.map(|channel| (f32::from(channel) * factor).round() as u8)
}

pub fn mix(from: Rgb, to: Rgb, amount: f32) -> Rgb {
    std::array::from_fn(|channel| {
        let (start, end) = (f32::from(from[channel]), f32::from(to[channel]));
        (start + (end - start) * amount).round() as u8
    })
}

pub fn blend(background: Rgb, foreground: Rgb, coverage: u8) -> Rgb {
    let coverage = u32::from(coverage);
    std::array::from_fn(|channel| {
        let back = u32::from(background[channel]) * (255 - coverage);
        let front = u32::from(foreground[channel]) * coverage;
        ((back + front + 127) / 255) as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_with_and_without_prefix() {
        assert_eq!(parse_hex("#0a1B2c").unwrap(), [10, 27, 44]);
        assert_eq!(parse_hex("ffffff").unwrap(), [255; 3]);
    }

    #[test]
    fn rejects_malformed_hex() {
        for text in ["", "#fff", "#gggggg", "+12345", "#1234567", "ééé"] {
            assert!(parse_hex(text).is_err(), "{text}");
        }
    }

    #[test]
    fn luminance_spans_the_full_range() {
        assert_eq!(luminance([0; 3]), 0);
        assert_eq!(luminance([255; 3]), 255);
    }

    #[test]
    fn blend_reaches_both_ends() {
        let (back, front) = ([10, 20, 30], [200, 100, 50]);
        assert_eq!(blend(back, front, 0), back);
        assert_eq!(blend(back, front, 255), front);
    }

    #[test]
    fn scale_saturates() {
        assert_eq!(scale([200, 100, 0], 2.0), [255, 200, 0]);
    }
}
