use super::decompress_vec;

const LENGTHS: [usize; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const DISTANCES: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];

#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    count: usize,
}

impl Bits {
    fn put(&mut self, value: usize, width: usize) {
        for bit in 0..width {
            if self.count.is_multiple_of(8) {
                self.bytes.push(0);
            }
            self.bytes[self.count / 8] |= (((value >> bit) & 1) as u8) << (self.count % 8);
            self.count += 1;
        }
    }

    fn code(&mut self, code: usize, width: usize) {
        for bit in (0..width).rev() {
            self.put(code >> bit, 1);
        }
    }

    fn align(&mut self) {
        self.count = self.bytes.len() * 8;
    }

    fn fixed(&mut self, symbol: usize) {
        match symbol {
            0..=143 => self.code(0x30 + symbol, 8),
            144..=255 => self.code(0x190 + symbol - 144, 9),
            256..=279 => self.code(symbol - 256, 7),
            _ => self.code(0xc0 + symbol - 280, 8),
        }
    }
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn bytes(&mut self, count: usize) -> Vec<u8> {
        (0..count).map(|_| self.next() as u8).collect()
    }
}

struct Fixed {
    bits: Bits,
    output: Vec<u8>,
}

impl Fixed {
    fn new() -> Self {
        let mut bits = Bits::default();
        bits.put(1, 1);
        bits.put(1, 2);
        Self {
            bits,
            output: Vec::new(),
        }
    }

    fn letters(&mut self, letters: &[u8]) {
        for &letter in letters {
            self.bits.fixed(usize::from(letter));
            self.output.push(letter);
        }
    }

    fn copy(&mut self, mut length: usize, distance: usize) {
        while length > 0 {
            let step = match length {
                259 | 260 => length - 3,
                _ => length.min(258),
            };
            let at = LENGTHS.iter().rposition(|&base| base <= step).unwrap();
            let extra = if at < 8 || at == 28 { 0 } else { at / 4 - 1 };
            self.bits.fixed(257 + at);
            self.bits.put(step - LENGTHS[at], extra);
            let code = DISTANCES
                .iter()
                .rposition(|&base| base <= distance)
                .unwrap();
            self.bits.code(code, 5);
            self.bits
                .put(distance - DISTANCES[code], (code / 2).saturating_sub(1));
            for _ in 0..step {
                self.output.push(self.output[self.output.len() - distance]);
            }
            length -= step;
        }
    }

    fn finish(mut self) -> (Vec<u8>, Vec<u8>) {
        self.bits.fixed(256);
        (self.bits.bytes, self.output)
    }
}

fn crc(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |state, &byte| {
        (0..8).fold(state ^ u32::from(byte), |value, _| {
            (value >> 1) ^ (0xedb8_8320 & (value & 1).wrapping_neg())
        })
    })
}

fn adler(data: &[u8]) -> u32 {
    let (a, b) = data.iter().fold((1u32, 0u32), |(a, b), &byte| {
        let a = (a + u32::from(byte)) % 65521;
        (a, (b + a) % 65521)
    });
    (b << 16) | a
}

fn stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut parts = data.chunks(65535).peekable();
    if data.is_empty() {
        return vec![1, 0, 0, 255, 255];
    }
    while let Some(part) = parts.next() {
        let length = part.len() as u16;
        out.push(u8::from(parts.peek().is_none()));
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&(!length).to_le_bytes());
        out.extend_from_slice(part);
    }
    out
}

fn gzip(body: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
    out.extend_from_slice(body);
    out.extend_from_slice(&crc(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

fn zlib(header: u8, body: &[u8], data: &[u8]) -> Vec<u8> {
    let check = (31 - u32::from(header) * 256 % 31) % 31;
    let mut out = vec![header, check as u8];
    out.extend_from_slice(body);
    out.extend_from_slice(&adler(data).to_be_bytes());
    out
}

fn open(input: &[u8], limit: usize) -> Option<Vec<u8>> {
    decompress_vec((limit as u64) << 4, input)
}

fn raw(input: &[u8], limit: usize) -> Option<Vec<u8>> {
    decompress_vec(3 | (limit as u64) << 4, input)
}

fn kept(input: &[u8], limit: usize) -> Option<Vec<u8>> {
    decompress_vec(3 | 8 | (limit as u64) << 4, input)
}

#[test]
fn checksums_hold_at_short_lengths_and_around_reductions() {
    for count in (0..=40).chain([5551, 5552, 5553, 11103, 11104, 11105, 700_001]) {
        let data = vec![255u8; count];
        let body = stored(&data);
        for (mut encoded, back) in [(gzip(&body, &data), 5), (zlib(0x78, &body, &data), 1)] {
            assert_eq!(open(&encoded, count).as_ref(), Some(&data), "{count}");
            let at = encoded.len() - back;
            encoded[at] ^= 1;
            assert_eq!(open(&encoded, count), None, "{count}");
        }
    }
}

#[test]
fn every_truncation_checksum_and_trailing_byte_is_rejected() {
    let data = b"Telegram payload data";
    let mut fixed = Fixed::new();
    fixed.letters(data);
    let (compressed, _) = fixed.finish();
    for body in [stored(data), compressed] {
        for encoded in [gzip(&body, data), zlib(0x78, &body, data)] {
            assert_eq!(open(&encoded, 4096).as_deref(), Some(&data[..]));
            for end in 0..encoded.len() {
                assert_eq!(open(&encoded[..end], 4096), None, "{end}");
            }
            let mut corrupt = encoded.clone();
            *corrupt.last_mut().unwrap() ^= 0x80;
            assert_eq!(open(&corrupt, 4096), None);
            assert_eq!(open(&[&encoded[..], &[0]].concat(), 4096), None);
            assert_eq!(open(&encoded.repeat(2), 4096), None);
        }
    }
}

#[test]
fn copies_from_every_distance_among_letters() {
    let mut random = Random(0x10_3982_ac67);
    let near: Vec<usize> = (1..=40).collect();
    for distances in [near, vec![255, 256, 257, 4095, 32767, 32768]] {
        for tail in 3..=23 {
            let mut fixed = Fixed::new();
            for &distance in distances.iter().chain(distances.iter().rev()) {
                for length in [3, 4, 15, 16, 17, 31, 32, 33, 200, 258, 259, 1000] {
                    if fixed.output.len() < distance {
                        fixed.letters(&random.bytes(distance - fixed.output.len()));
                    }
                    fixed.copy(length, distance);
                    let between = random.next() as usize % 9;
                    fixed.letters(&random.bytes(between));
                }
            }
            fixed.copy(tail, distances[tail % distances.len()]);
            let (body, data) = fixed.finish();
            let end = data.len();
            for (encoded, format) in [
                (gzip(&body, &data), 1),
                (zlib(0x78, &body, &data), 2),
                (body.clone(), 3),
            ] {
                let read = |limit: usize| decompress_vec(format | (limit as u64) << 4, &encoded);
                assert_eq!(read(end).as_ref(), Some(&data));
                assert_eq!(read(1 << 20).as_ref(), Some(&data));
                assert_eq!(read(end - 1), None);
            }
        }
    }
}

#[test]
fn distances_stay_inside_the_window_of_the_header() {
    let mut random = Random(0x10_3982_ac67);
    let long = random.bytes(200_000);
    assert_eq!(
        open(&gzip(&stored(&long), &long), long.len()).as_ref(),
        Some(&long)
    );
    for bits in 9..=15u8 {
        let window = 1usize << bits;
        for distance in [window, window + 1] {
            if distance > 32768 {
                continue;
            }
            let mut fixed = Fixed::new();
            fixed.letters(&random.bytes(distance));
            fixed.copy(258, distance);
            let (body, data) = fixed.finish();
            let encoded = zlib((bits - 8) << 4 | 8, &body, &data);
            let expected = (distance == window).then_some(data);
            assert_eq!(open(&encoded, 40_000), expected, "{bits} {distance}");
        }
    }
    let part = random.bytes(1000);
    for tail in [0, 40] {
        let mut fixed = Fixed::new();
        fixed.letters(&part);
        fixed.copy(1000, 1000);
        fixed.letters(&random.bytes(tail));
        let (body, data) = fixed.finish();
        for (header, accepted) in [(0x18, false), (0x28, true), (0x78, true)] {
            let encoded = zlib(header, &body, &data);
            assert_eq!(open(&encoded, 3000), accepted.then(|| data.clone()));
        }
    }
}

fn canonical(lengths: &[usize]) -> Vec<usize> {
    let mut codes = vec![0; lengths.len()];
    let mut code = 0;
    for length in 1..=15 {
        for (symbol, &held) in lengths.iter().enumerate() {
            if held == length {
                codes[symbol] = code;
                code += 1;
            }
        }
        code <<= 1;
    }
    codes
}

fn block(
    literals: &[usize],
    distances: &[usize],
    last: bool,
    body: impl FnOnce(&mut Bits, &[usize], &[usize]),
) -> Bits {
    let mut bits = Bits::default();
    bits.put(usize::from(last), 1);
    bits.put(2, 2);
    bits.put(literals.len() - 257, 5);
    bits.put(distances.len() - 1, 5);
    bits.put(15, 4);
    for symbol in [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ] {
        bits.put(if symbol < 16 { 4 } else { 0 }, 3);
    }
    for &length in literals.iter().chain(distances) {
        bits.code(length, 4);
    }
    body(&mut bits, &canonical(literals), &canonical(distances));
    bits
}

fn letters_and_end(longest: usize) -> Vec<usize> {
    let mut literals = vec![0; 258];
    for (index, held) in literals.iter_mut().enumerate().take(longest - 1) {
        *held = index + 1;
    }
    (literals[256], literals[257]) = (longest, longest);
    literals
}

#[test]
fn codes_of_every_length_and_every_truncation() {
    for longest in 2..=15 {
        let mut literals = vec![0; 257];
        for index in 0..longest - 1 {
            literals[index * 7] = index + 1;
        }
        (literals[255], literals[256]) = (longest, longest);
        let used: Vec<usize> = (0..256).filter(|&index| literals[index] != 0).collect();
        let source: Vec<usize> = (0..300)
            .map(|at| used[(at * at + at / 7) % used.len()])
            .collect();
        let encoded = block(&literals, &[0], true, |bits, codes, _| {
            for &symbol in &source {
                bits.code(codes[symbol], literals[symbol]);
            }
            bits.code(codes[256], literals[256]);
        })
        .bytes;
        let expected: Vec<u8> = source.iter().map(|&symbol| symbol as u8).collect();
        assert_eq!(raw(&encoded, 300), Some(expected), "{longest}");
        assert_eq!(raw(&encoded, 299), None);
        for end in 0..encoded.len() {
            assert_eq!(raw(&encoded[..end], 300), None, "{longest} {end}");
        }
    }
}

#[test]
fn long_runs_of_letters_with_ten_bit_codes() {
    let mut literals = vec![10; 258];
    (literals[0], literals[1]) = (1, 2);
    let source: Vec<usize> = (0..2000)
        .map(|at| match at % 97 {
            0 => at / 97 % 2,
            _ => 2 + at * 7 % 254,
        })
        .collect();
    let encoded = block(&literals, &[0], true, |bits, codes, _| {
        for &symbol in &source {
            bits.code(codes[symbol], literals[symbol]);
        }
        bits.code(codes[256], literals[256]);
    })
    .bytes;
    let expected: Vec<u8> = source.iter().map(|&symbol| symbol as u8).collect();
    assert_eq!(raw(&encoded, 2000), Some(expected));
}

#[test]
fn the_last_bit_of_the_end_code_is_needed() {
    for longest in [2, 9, 10, 15] {
        let literals = letters_and_end(longest);
        let mut cut = 0;
        for letters in 0..8 {
            let bits = block(&literals, &[0], true, |bits, codes, _| {
                for _ in 0..letters {
                    bits.code(codes[0], 1);
                }
                bits.code(codes[256], longest);
            });
            assert_eq!(raw(&bits.bytes, 8), Some(vec![0; letters]));
            assert_eq!(raw(&bits.bytes[..bits.bytes.len() - 1], 8), None);
            cut += usize::from(bits.count % 8 == 1);
        }
        assert_eq!(cut, 1);
    }
}

#[test]
fn distance_codes_that_are_missing_or_alone() {
    let mut literals = vec![0; 258];
    (literals[65], literals[256], literals[257]) = (1, 2, 2);
    let cases: [(&[usize], usize, &str); 5] = [
        (&[1], 0, "AAAA"),
        (&[1], 1, ""),
        (&[0], 0, ""),
        (&[0, 1], 0, ""),
        (&[1, 1], 1, ""),
    ];
    for (distances, code, expected) in cases {
        let bits = block(&literals, distances, true, |bits, codes, _| {
            bits.code(codes[65], 1);
            bits.code(codes[257], 2);
            bits.code(code, 1);
            bits.code(codes[256], 2);
        });
        assert_eq!(
            raw(&bits.bytes, 100),
            (!expected.is_empty()).then(|| expected.into()),
            "{distances:?} {code}"
        );
    }
}

#[test]
fn reserved_codes_of_fixed_blocks_are_rejected() {
    for tail in [0, 40] {
        for (length, width, distance, accepted) in [
            (1, 7, 0, true),
            (1, 7, 30, false),
            (1, 7, 31, false),
            (0xc5, 8, 0, true),
            (0xc6, 8, 0, false),
            (0xc7, 8, 0, false),
        ] {
            let mut bits = Bits::default();
            bits.put(1, 1);
            bits.put(1, 2);
            bits.fixed(65);
            bits.code(length, width);
            bits.code(distance, 5);
            for _ in 0..tail {
                bits.fixed(66);
            }
            bits.put(0, 7);
            let mut expected = vec![65u8; if width == 7 { 4 } else { 259 }];
            expected.resize(expected.len() + tail, 66);
            assert_eq!(
                raw(&bits.bytes, 1000),
                accepted.then_some(expected),
                "{length} {distance}"
            );
        }
    }
}

#[test]
fn stored_blocks_between_compressed_ones() {
    let mut literals = vec![0; 257];
    (literals[65], literals[66], literals[256]) = (1, 2, 2);
    for letters in 0..20 {
        let mut bits = block(&literals, &[0], false, |bits, codes, _| {
            for _ in 0..letters {
                bits.code(codes[65], 1);
            }
            bits.code(codes[256], 2);
        });
        bits.put(0, 3);
        bits.align();
        for byte in [3, 0, 252, 255, 1, 2, 3] {
            bits.put(byte, 8);
        }
        let mut encoded = bits.bytes;
        encoded.extend(
            block(&literals, &[0], true, |bits, codes, _| {
                bits.code(codes[66], 2);
                bits.code(codes[256], 2);
            })
            .bytes,
        );
        let mut expected = vec![65u8; letters];
        expected.extend([1, 2, 3, 66]);
        assert_eq!(raw(&encoded, expected.len()).as_ref(), Some(&expected));
        encoded.push(0);
        assert_eq!(raw(&encoded, expected.len()), None);
    }
}

#[test]
fn output_before_the_end_of_damage_is_kept_only_when_asked() {
    let mut literals = vec![0; 257];
    (literals[65], literals[66], literals[256]) = (1, 2, 2);
    let mut whole = block(&literals, &[0], false, |bits, codes, _| {
        for _ in 0..40 {
            bits.code(codes[65], 1);
        }
        bits.code(codes[256], 2);
    })
    .bytes;
    for (limit, count) in [(100, 40), (40, 40), (7, 7), (0, 0)] {
        assert_eq!(raw(&whole, limit), None);
        assert_eq!(kept(&whole, limit), Some(vec![65; count]));
    }
    whole.push(7);
    assert_eq!(kept(&whole, 100), Some(vec![65; 40]));
    assert_eq!(kept(&[7], 100), Some(Vec::new()));
    let mut literals = vec![0; 258];
    (literals[65], literals[256], literals[257]) = (1, 2, 2);
    let mut ends: Vec<(usize, usize)> = vec![(0, 0)];
    let long = block(&literals, &[1], true, |bits, codes, distances| {
        for step in 0..400 {
            let copies = step % 3 == 2;
            bits.code(
                codes[if copies { 257 } else { 65 }],
                1 + usize::from(copies),
            );
            if copies {
                bits.code(distances[0], 1);
            }
            ends.push((bits.count, ends[step].1 + if copies { 3 } else { 1 }));
        }
        bits.code(codes[256], 2);
    })
    .bytes;
    for size in 1..long.len() {
        let count = ends.iter().rfind(|end| end.0 <= size * 8).unwrap().1;
        for limit in [count / 2, count.saturating_sub(1), count, 2000] {
            assert_eq!(
                kept(&long[..size], limit),
                Some(vec![65; count.min(limit)]),
                "{size} {limit}"
            );
        }
    }
}
