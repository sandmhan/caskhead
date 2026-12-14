//! Synthetic black-box contract for the offline retail raster reader.

use caskhead::{domain::Symbology, retail::decode_luma};

const HEIGHT: usize = 80;

struct Fixture<'a> {
    format: &'a str,
    digits: &'a str,
    gtin: &'a str,
    modules: &'a str,
}

fn fixtures() -> impl Iterator<Item = Fixture<'static>> {
    include_str!("../fixtures/retail-codes.txt")
        .lines()
        .map(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            let &[format, digits, gtin, modules] = fields.as_slice() else {
                panic!("invalid fixture: {line}");
            };
            Fixture {
                format,
                digits,
                gtin,
                modules,
            }
        })
}

#[derive(Clone)]
struct Image {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl Image {
    fn from_modules(modules: &str) -> Self {
        let mut row = vec![255; 36];
        for module in modules.bytes() {
            row.extend(
                [match module {
                    b'0' => 255,
                    b'1' => 0,
                    _ => panic!("invalid module"),
                }; 3],
            );
        }
        row.extend([255; 36]);
        Self {
            width: row.len(),
            height: HEIGHT,
            pixels: row.repeat(HEIGHT),
        }
    }

    fn rotate(&self) -> Self {
        let mut pixels = vec![255; self.pixels.len()];
        for y in 0..self.height {
            for x in 0..self.width {
                pixels[x * self.height + (self.height - 1 - y)] = self.pixels[y * self.width + x];
            }
        }
        Self {
            width: self.height,
            height: self.width,
            pixels,
        }
    }

    fn decode(&self) -> Option<caskhead::domain::Barcode> {
        decode_luma(self.width as u32, self.height as u32, &self.pixels)
    }

    fn blur(&self) -> Self {
        let mut image = self.clone();
        for y in 0..self.height {
            for x in 1..self.width - 1 {
                let i = y * self.width + x;
                image.pixels[i] = ((u16::from(self.pixels[i - 1])
                    + 6 * u16::from(self.pixels[i])
                    + u16::from(self.pixels[i + 1]))
                    / 8) as u8;
            }
        }
        image
    }

    fn glare(&self) -> Self {
        let mut image = self.clone();
        image.pixels[(self.height / 3) * self.width..(self.height / 2 + 1) * self.width].fill(255);
        image
    }

    fn obscured(&self) -> Self {
        let mut image = self.clone();
        for row in image.pixels.chunks_exact_mut(self.width) {
            row[self.width * 5 / 12..self.width * 7 / 12].fill(0);
        }
        image
    }
}

fn assert_expected(image: &Image, fixture: &Fixture<'_>, context: &str) {
    let actual = image.decode().unwrap_or_else(|| {
        panic!(
            "{context}: no match for {} {}",
            fixture.format, fixture.digits
        )
    });
    let symbology = match fixture.format {
        "UPC_A" => Symbology::UpcA,
        "UPC_E" => Symbology::UpcE,
        "EAN_8" => Symbology::Ean8,
        "EAN_13" => Symbology::Ean13,
        _ => panic!("unknown fixture format"),
    };
    assert_eq!(actual.symbology(), symbology, "{context}");
    assert_eq!(actual.original(), fixture.digits, "{context}");
    assert_eq!(actual.gtin14(), fixture.gtin, "{context}");
}

#[test]
fn all_fixture_codes_at_four_rotations() {
    let mut counts = (0, 0);
    for fixture in fixtures() {
        let mut image = Image::from_modules(fixture.modules);
        if fixture.gtin == "reject" {
            counts.1 += 1;
        } else {
            counts.0 += 1;
        }
        for degrees in [0, 90, 180, 270] {
            let context = format!("{} {} at {degrees} degrees", fixture.format, fixture.digits);
            if fixture.gtin == "reject" {
                assert_eq!(image.decode(), None, "bad checksum: {context}");
            } else {
                assert_expected(&image, &fixture, &context);
            }
            image = image.rotate();
        }
    }
    assert_eq!(counts, (7, 4));
}

#[test]
fn mild_blur_and_horizontal_glare_preserve_positive_codes() {
    for fixture in fixtures().filter(|f| f.gtin != "reject") {
        let image = Image::from_modules(fixture.modules);
        assert_expected(&image.blur(), &fixture, "mild blur");
        assert_expected(&image.glare(), &fixture, "horizontal glare");
    }
}

#[test]
fn obscuration_must_not_produce_a_different_code() {
    for fixture in fixtures().filter(|f| f.gtin != "reject") {
        let image = Image::from_modules(fixture.modules).obscured();
        if image.decode().is_some() {
            assert_expected(&image, &fixture, "obscuration");
        }
    }
}

#[test]
fn rejects_malformed_rasters_and_enforces_the_pixel_limit() {
    let fixture = fixtures().next().unwrap();
    let image = Image::from_modules(fixture.modules);
    let w = image.width as u32;
    let h = image.height as u32;
    assert_eq!(decode_luma(0, h, &[]), None);
    assert_eq!(decode_luma(w, 0, &[]), None);
    assert_eq!(
        decode_luma(w, h, &image.pixels[..image.pixels.len() - 1]),
        None
    );
    let mut extra = image.pixels.clone();
    extra.push(255);
    assert_eq!(decode_luma(w, h, &extra), None);
    assert_eq!(decode_luma(u32::MAX, u32::MAX, &[]), None);
    // Check both sides of the limit with the same decodable symbol and a
    // correctly sized buffer.
    let mut row = vec![255; 5000];
    row[100..100 + image.width].copy_from_slice(&image.pixels[..image.width]);
    let within_limit = Image {
        width: 5000,
        height: 4000,
        pixels: row.repeat(4000),
    };
    assert_expected(&within_limit, &fixture, "pixel limit");
    drop(within_limit);
    row.push(255);
    assert_eq!(decode_luma(5001, 4000, &row.repeat(4000)), None);
}

#[test]
fn blank_and_conflicting_stacked_codes_are_rejected() {
    assert_eq!(decode_luma(160, 80, &[255; 160 * 80]), None);
    let mut positive = fixtures().filter(|f| f.gtin != "reject");
    let top = Image::from_modules(positive.next().unwrap().modules);
    let bottom = Image::from_modules(positive.find(|f| f.format == "EAN_13").unwrap().modules);
    assert_eq!(top.width, bottom.width);
    let mut pixels = top.pixels;
    pixels.extend(vec![255; top.width * 20]);
    pixels.extend(bottom.pixels);
    assert_eq!(
        decode_luma(top.width as u32, (HEIGHT * 2 + 20) as u32, &pixels),
        None
    );
}

#[test]
fn equivalent_keys_with_different_observed_codes_are_ambiguous() {
    let compact = fixtures().find(|f| f.digits == "01234505").unwrap();
    // UPC-A 012000003455 represents the same GTIN as the compact UPC-E.
    let expanded = concat!(
        "101",
        "000110100110010010011000110100011010001101",
        "01010",
        "111001011100101000010101110010011101001110",
        "101"
    );
    assert_expected(
        &Image::from_modules(expanded),
        &Fixture {
            format: "UPC_A",
            digits: "012000003455",
            gtin: compact.gtin,
            modules: expanded,
        },
        "expanded code alone",
    );
    let both = format!("{}{}{expanded}", compact.modules, "0".repeat(24));
    assert_eq!(Image::from_modules(&both).decode(), None);
}
