use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

pub const V4_KEY: [u8; 20] = [
    0x05, 0x3D, 0x83, 0x07, 0xF9, 0xE5, 0xF0, 0x88, 0xEB, 0x5E, 0xA6, 0x68, 0x6C, 0xF0, 0x37, 0xC7,
    0xE4, 0xEF, 0xD2, 0xD6,
];

pub const V5_KEY: [u8; 16] = [
    0xCD, 0x7E, 0x79, 0x6F, 0x2A, 0xB2, 0x5D, 0xCB, 0x55, 0xFF, 0xC8, 0xEF, 0x83, 0x64, 0xC4, 0x70,
];

pub const V6_KEY: [u8; 16] = [
    0xA9, 0x4A, 0x41, 0x95, 0xE2, 0x01, 0x43, 0x2D, 0x9B, 0xCB, 0x46, 0x04, 0x05, 0xD8, 0x4A, 0x21,
];

const SBOX: [u8; 256] = [
    0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
    0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
    0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
    0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
    0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
    0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
    0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
    0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
    0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
    0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
    0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
    0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08,
    0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
    0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
    0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
    0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
];

const INV_SBOX: [u8; 256] = [
    0x52, 0x09, 0x6a, 0xd5, 0x30, 0x36, 0xa5, 0x38, 0xbf, 0x40, 0xa3, 0x9e, 0x81, 0xf3, 0xd7, 0xfb,
    0x7c, 0xe3, 0x39, 0x82, 0x9b, 0x2f, 0xff, 0x87, 0x34, 0x8e, 0x43, 0x44, 0xc4, 0xde, 0xe9, 0xcb,
    0x54, 0x7b, 0x94, 0x32, 0xa6, 0xc2, 0x23, 0x3d, 0xee, 0x4c, 0x95, 0x0b, 0x42, 0xfa, 0xc3, 0x4e,
    0x08, 0x2e, 0xa1, 0x66, 0x28, 0xd9, 0x24, 0xb2, 0x76, 0x5b, 0xa2, 0x49, 0x6d, 0x8b, 0xd1, 0x25,
    0x72, 0xf8, 0xf6, 0x64, 0x86, 0x68, 0x98, 0x16, 0xd4, 0xa4, 0x5c, 0xcc, 0x5d, 0x65, 0xb6, 0x92,
    0x6c, 0x70, 0x48, 0x50, 0xfd, 0xed, 0xb9, 0xda, 0x5e, 0x15, 0x46, 0x57, 0xa7, 0x8d, 0x9d, 0x84,
    0x90, 0xd8, 0xab, 0x00, 0x8c, 0xbc, 0xd3, 0x0a, 0xf7, 0xe4, 0x58, 0x05, 0xb8, 0xb3, 0x45, 0x06,
    0xd0, 0x2c, 0x1e, 0x8f, 0xca, 0x3f, 0x0f, 0x02, 0xc1, 0xaf, 0xbd, 0x03, 0x01, 0x13, 0x8a, 0x6b,
    0x3a, 0x91, 0x11, 0x41, 0x4f, 0x67, 0xdc, 0xea, 0x97, 0xf2, 0xcf, 0xce, 0xf0, 0xb4, 0xe6, 0x73,
    0x96, 0xac, 0x74, 0x22, 0xe7, 0xad, 0x35, 0x85, 0xe2, 0xf9, 0x37, 0xe8, 0x1c, 0x75, 0xdf, 0x6e,
    0x47, 0xf1, 0x1a, 0x71, 0x1d, 0x29, 0xc5, 0x89, 0x6f, 0xb7, 0x62, 0x0e, 0xaa, 0x18, 0xbe, 0x1b,
    0xfc, 0x56, 0x3e, 0x4b, 0xc6, 0xd2, 0x79, 0x20, 0x9a, 0xdb, 0xc0, 0xfe, 0x78, 0xcd, 0x5a, 0xf4,
    0x1f, 0xdd, 0xa8, 0x33, 0x88, 0x07, 0xc7, 0x31, 0xb1, 0x12, 0x10, 0x59, 0x27, 0x80, 0xec, 0x5f,
    0x60, 0x51, 0x7f, 0xa9, 0x19, 0xb5, 0x4a, 0x0d, 0x2d, 0xe5, 0x7a, 0x9f, 0x93, 0xc9, 0x9c, 0xef,
    0xa0, 0xe0, 0x3b, 0x4d, 0xae, 0x2a, 0xf5, 0xb0, 0xc8, 0xeb, 0xbb, 0x3c, 0x83, 0x53, 0x99, 0x61,
    0x17, 0x2b, 0x04, 0x7e, 0xba, 0x77, 0xd6, 0x26, 0xe1, 0x69, 0x14, 0x63, 0x55, 0x21, 0x0c, 0x7d,
];

pub type Block = [u8; 16];

const BLOCK_SIZE: usize = 16;

/// Enough round keys for the longest schedule, the 160-bit v4 key.
const MAX_ROUND_KEYS: usize = 12;

pub static V4: Cipher = Cipher::new(&V4_KEY, Variant::Standard);
pub static V5: Cipher = Cipher::new(&V5_KEY, Variant::Standard);
pub static V6: Cipher = Cipher::new(&V6_KEY, Variant::Tweaked);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Standard,
    /// KMS v6 flips bits of the first state byte in rounds 4, 6 and 8.
    Tweaked,
}

/// AES with the key sizes and round changes that KMS uses.
#[derive(Clone, Debug)]
pub struct Cipher {
    round_keys: [Block; MAX_ROUND_KEYS],
    rounds: usize,
    variant: Variant,
}

impl Cipher {
    /// Expands `key`, which must be 16 bytes or the 20 bytes of KMS v4.
    ///
    /// # Panics
    ///
    /// Panics on any other key size, at compile time when used in a constant.
    pub const fn new<const N: usize>(key: &[u8; N], variant: Variant) -> Self {
        assert!(N == 16 || N == 20, "KMS keys are 16 or 20 bytes long");

        let rounds = N / 4 + 6;
        let mut round_keys = [[0; BLOCK_SIZE]; MAX_ROUND_KEYS];
        let mut word = [0; 4];
        let mut round_constant = 1;
        let mut index = 0;

        while index < BLOCK_SIZE * (rounds + 1) {
            if index >= N && index % N == 0 {
                word = [
                    SBOX[word[1] as usize] ^ round_constant,
                    SBOX[word[2] as usize],
                    SBOX[word[3] as usize],
                    SBOX[word[0] as usize],
                ];
                round_constant = double(round_constant);
            }

            let byte = if index < N {
                key[index]
            } else {
                let earlier = index - N;
                round_keys[earlier / BLOCK_SIZE][earlier % BLOCK_SIZE] ^ word[index % 4]
            };
            round_keys[index / BLOCK_SIZE][index % BLOCK_SIZE] = byte;
            word[index % 4] = byte;
            index += 1;
        }

        Self {
            round_keys,
            rounds,
            variant,
        }
    }

    pub fn encrypt_block(&self, block: Block) -> Block {
        let mut state = xor(block, self.round_keys[0]);

        for round in 1..self.rounds {
            state = shift_rows(state.map(|byte| SBOX[usize::from(byte)]));
            mix_columns(&mut state);
            state[0] ^= self.tweak(round);
            state = xor(state, self.round_keys[round]);
        }

        state = shift_rows(state.map(|byte| SBOX[usize::from(byte)]));
        xor(state, self.round_keys[self.rounds])
    }

    pub fn decrypt_block(&self, block: Block) -> Block {
        let mut state = xor(block, self.round_keys[self.rounds]);

        for round in (1..self.rounds).rev() {
            state = unshift_rows(state).map(|byte| INV_SBOX[usize::from(byte)]);
            state = xor(state, self.round_keys[round]);
            state[0] ^= self.tweak(round);
            unmix_columns(&mut state);
        }

        state = unshift_rows(state).map(|byte| INV_SBOX[usize::from(byte)]);
        xor(state, self.round_keys[0])
    }

    /// Pads `data` with PKCS#7 and encrypts it in CBC mode, reusing its buffer.
    pub fn encrypt(&self, iv: Block, mut data: Vec<u8>) -> Vec<u8> {
        let padding = BLOCK_SIZE - data.len() % BLOCK_SIZE;
        data.resize(data.len() + padding, padding.to_le_bytes()[0]);

        let mut previous = iv;
        for block in data.as_chunks_mut().0 {
            *block = self.encrypt_block(xor(*block, previous));
            previous = *block;
        }

        data
    }

    /// Decrypts CBC data and strips its PKCS#7 padding.
    pub fn decrypt(&self, iv: Block, data: &[u8]) -> Result<Vec<u8>> {
        let (blocks, rest) = data.as_chunks();
        if blocks.is_empty() || !rest.is_empty() {
            return Err(Error::InvalidValue {
                field: "ciphertext",
                detail: format!("{} bytes is not a whole number of blocks", data.len()),
            });
        }

        let mut output = Vec::with_capacity(data.len());
        let mut previous = iv;
        for block in blocks {
            output.extend_from_slice(&xor(self.decrypt_block(*block), previous));
            previous = *block;
        }

        strip_padding(&mut output)?;
        Ok(output)
    }

    fn tweak(&self, round: usize) -> u8 {
        match (self.variant, round) {
            (Variant::Tweaked, 4) => 0x73,
            (Variant::Tweaked, 6) => 0x09,
            (Variant::Tweaked, 8) => 0xe4,
            _ => 0,
        }
    }
}

pub fn xor(left: Block, right: Block) -> Block {
    std::array::from_fn(|index| left[index] ^ right[index])
}

/// Multiplies by two in the AES field.
const fn double(value: u8) -> u8 {
    (value << 1) ^ ((value >> 7) * 0x1b)
}

/// Moves row `r` of the column-major state left by `r` columns.
fn shift_rows(state: Block) -> Block {
    std::array::from_fn(|index| state[(index + 4 * (index % 4)) % BLOCK_SIZE])
}

fn unshift_rows(state: Block) -> Block {
    std::array::from_fn(|index| state[(index + 12 * (index % 4)) % BLOCK_SIZE])
}

fn mix_columns(state: &mut Block) {
    for column in state.as_chunks_mut::<4>().0 {
        let first = column[0];
        let sum = column.iter().fold(0, |sum, byte| sum ^ byte);

        for row in 0..4 {
            let next = if row == 3 { first } else { column[row + 1] };
            column[row] ^= sum ^ double(column[row] ^ next);
        }
    }
}

/// The inverse matrix factors into this correction followed by `mix_columns`.
fn unmix_columns(state: &mut Block) {
    for column in state.as_chunks_mut::<4>().0 {
        let even = double(double(column[0] ^ column[2]));
        let odd = double(double(column[1] ^ column[3]));

        column[0] ^= even;
        column[1] ^= odd;
        column[2] ^= even;
        column[3] ^= odd;
    }

    mix_columns(state);
}

fn strip_padding(data: &mut Vec<u8>) -> Result<()> {
    let padding = data.last().copied().ok_or(Error::InvalidPadding)?;
    let length = usize::from(padding);
    if !(1..=BLOCK_SIZE).contains(&length) || length > data.len() {
        return Err(Error::InvalidPadding);
    }

    let end = data.len() - length;
    if data[end..].iter().any(|byte| *byte != padding) {
        return Err(Error::InvalidPadding);
    }

    data.truncate(end);
    Ok(())
}

/// CMAC-like hash of KMS v4, which pads the last block but skips the subkeys.
pub fn v4_hash(message: &[u8]) -> Block {
    let (blocks, rest) = message.as_chunks();

    let mut hash = [0; BLOCK_SIZE];
    for block in blocks {
        hash = V4.encrypt_block(xor(hash, *block));
    }

    let mut last = [0; BLOCK_SIZE];
    last[..rest.len()].copy_from_slice(rest);
    last[rest.len()] = 0x80;

    V4.encrypt_block(xor(hash, last))
}

pub fn sha256(message: &[u8]) -> [u8; 32] {
    Sha256::digest(message).into()
}

/// HMAC-SHA256 cut to its second half, as KMS v6 sends it.
pub fn hmac_tag(key: &Block, message: &[u8]) -> Block {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts keys of any length");
    mac.update(message);

    second_half(mac.finalize().into_bytes().into())
}

/// Derives the v6 HMAC key, which changes about every four hours of `request_time`.
pub fn mac_key(request_time: u64) -> Block {
    let seed = (request_time / 0x0000_0022_8168_89bd)
        .wrapping_mul(0x0000_0020_8cba_b5ed)
        .wrapping_add(0x3156_cd5a_c628_477a);

    second_half(sha256(&seed.to_le_bytes()))
}

fn second_half(digest: [u8; 32]) -> Block {
    std::array::from_fn(|index| digest[BLOCK_SIZE + index])
}

pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    let difference = left
        .iter()
        .zip(right)
        .fold(0, |difference, (a, b)| difference | (a ^ b));

    left.len() == right.len() && difference == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_aes_block_vector_matches_fips_197() {
        let key: Block = std::array::from_fn(|index| index.to_le_bytes()[0]);
        let plaintext: Block = std::array::from_fn(|index| index.to_le_bytes()[0] * 0x11);
        let expected = [
            0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4,
            0xc5, 0x5a,
        ];

        let cipher = Cipher::new(&key, Variant::Standard);
        assert_eq!(cipher.encrypt_block(plaintext), expected);
        assert_eq!(cipher.decrypt_block(expected), plaintext);
    }

    #[test]
    fn cbc_round_trips_at_every_alignment() {
        let iv = [0x5a; BLOCK_SIZE];

        for cipher in [&V4, &V5, &V6] {
            for length in 0..=33 {
                let data = vec![0x42; length];
                let encrypted = cipher.encrypt(iv, data.clone());

                assert_eq!(cipher.decrypt(iv, &encrypted).unwrap(), data);
            }
        }
    }
}
