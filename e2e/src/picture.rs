//! Colors of a picture, to check what was drawn and not only what was set

/// Red, green, blue and how opaque.
pub type Color = [u8; 4];

/// A decoded picture.
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pixels: Vec<Color>,
}

impl Picture {
    /// `decoded`: what uti writes for `decode:`.
    pub(crate) fn new(decoded: &[u8]) -> Self {
        let number = |i: usize| {
            let bytes = decoded[i..i + 4].try_into().expect("four bytes");
            u32::from_le_bytes(bytes) as usize
        };
        let pixels = decoded[8..].as_chunks::<4>().0.to_vec();
        let (width, height) = (number(0), number(4));
        assert_eq!(pixels.len(), width * height, "a whole picture");
        Self {
            width,
            height,
            pixels,
        }
    }

    /// The color at a place.
    pub fn at(&self, [x, y]: [f64; 2]) -> Color {
        let (x, y) = (x.max(0.0) as usize, y.max(0.0) as usize);
        self.pixels[y.min(self.height - 1) * self.width + x.min(self.width - 1)]
    }
}

/// `top`, with its opacity, over the opaque color `below`.
pub fn over(top: Color, below: Color) -> Color {
    let alpha = f64::from(top[3]) / 255.0;
    let mix =
        |i: usize| (f64::from(top[i]) * alpha + f64::from(below[i]) * (1.0 - alpha)).round() as u8;
    [mix(0), mix(1), mix(2), 255]
}

/// Whether two colors differ by no more than `tolerance` in any part.
pub fn near(a: Color, b: Color, tolerance: u8) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= tolerance)
}

/// The contrast of two opaque colors as WCAG has it, 1 to 21: text needs 4.5.
pub fn contrast(a: Color, b: Color) -> f64 {
    let luminance = |c: Color| {
        let part = |i: usize| {
            let v = f64::from(c[i]) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(0) + 0.7152 * part(1) + 0.0722 * part(2)
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: Color = [0, 0, 0, 255];
    const WHITE: Color = [255, 255, 255, 255];

    #[test]
    fn colors_mix_and_compare() {
        assert_eq!(over([255, 255, 255, 51], BLACK), [51, 51, 51, 255]);
        assert_eq!(over([1, 2, 3, 255], WHITE), [1, 2, 3, 255]);
        assert!(near([10, 10, 10, 255], [12, 9, 10, 255], 2));
        assert!(!near([10, 10, 10, 255], [13, 9, 10, 255], 2));
        assert!((contrast(BLACK, WHITE) - 21.0).abs() < 0.01);
        assert!((contrast([119, 119, 119, 255], WHITE) - 4.48).abs() < 0.01);
    }

    #[test]
    fn a_picture_has_lines_from_the_top() {
        let mut decoded = [2u32.to_le_bytes(), 2u32.to_le_bytes()].concat();
        for i in 0..4 {
            decoded.extend([i, 0, 0, 255]);
        }
        let picture = Picture::new(&decoded);
        assert_eq!(picture.at([1.0, 0.0])[0], 1);
        assert_eq!(picture.at([0.5, 1.9])[0], 2);
        assert_eq!(picture.at([9.0, 9.0])[0], 3);
    }
}
