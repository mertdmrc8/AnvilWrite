//! Saf Rust AES-256-CTR + PBKDF2-HMAC-SHA256 + HMAC-SHA256 kimlik doğrulamalı (Encrypt-then-MAC)
//! belge şifreleme motoru (`.awdoc` biçimi — harici kripto bağımlılığı olmadan).
//!
//! Dosya yapısı:
//! - `AWENC3` (6 bayt sihirli başlık — PBKDF2 310.000 tur + OS CSPRNG) veya eski `AWENC2` (10.000 tur, geriye uyumlu okuma)
//! - `salt` (16 bayt kriptografik rastgele tuz)
//! - `iv` (16 bayt kriptografik rastgele başlangıç sayacı / nonce)
//! - `ciphertext` (AES-256-CTR ile şifrelenmiş `.docx` baytları)
//! - `tag` (32 bayt HMAC-SHA256(mac_key, magic || salt || iv || ciphertext))

use std::sync::atomic::{compiler_fence, Ordering};

use crate::IoError;

const MAGIC_V2: &[u8; 6] = b"AWENC2";
const MAGIC_V3: &[u8; 6] = b"AWENC3";
const SALT_LEN: usize = 16;
const IV_LEN: usize = 16;
const TAG_LEN: usize = 32;
const PBKDF2_ITERS_V2: u32 = 10_000;
const PBKDF2_ITERS_V3: u32 = 310_000;

/// Hassas anahtar tamponlarını derleyici optimizasyonlarına karşı güvenli şekilde sıfırlar.
fn zeroize_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        unsafe {
            std::ptr::write_volatile(b, 0);
        }
    }
    compiler_fence(Ordering::SeqCst);
}

/// Ham baytları verilen parola ile AES-256-CTR + HMAC-SHA256 (`AWENC3`, 310.000 tur) kullanarak şifreler.
pub fn encrypt_bytes(plaintext: &[u8], password: &str) -> Result<Vec<u8>, IoError> {
    if password.is_empty() {
        return Err(IoError::Crypto("Parola boş olamaz".to_string()));
    }
    let salt = generate_csprng_16()?;
    let iv = generate_csprng_16()?;

    let mut derived = pbkdf2_hmac_sha256(password.as_bytes(), &salt, PBKDF2_ITERS_V3, 64);
    let mut enc_key = [0u8; 32];
    let mut mac_key = [0u8; 32];
    enc_key.copy_from_slice(&derived[..32]);
    mac_key.copy_from_slice(&derived[32..64]);
    zeroize_bytes(&mut derived);

    let mut ciphertext = plaintext.to_vec();
    aes256_ctr_xor(&enc_key, &iv, &mut ciphertext);
    zeroize_bytes(&mut enc_key);

    let mut out =
        Vec::with_capacity(MAGIC_V3.len() + SALT_LEN + IV_LEN + ciphertext.len() + TAG_LEN);
    out.extend_from_slice(MAGIC_V3);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&iv);
    out.extend_from_slice(&ciphertext);
    let tag = hmac_sha256(&mac_key, &out);
    zeroize_bytes(&mut mac_key);
    out.extend_from_slice(&tag);
    Ok(out)
}

/// `.awdoc` şifreli baytlarını doğrular (constant-time HMAC) ve çözer (`AWENC3` ve geriye uyumlu `AWENC2`).
pub fn decrypt_bytes(blob: &[u8], password: &str) -> Result<Vec<u8>, IoError> {
    let min_len = MAGIC_V3.len() + SALT_LEN + IV_LEN + TAG_LEN;
    if blob.len() < min_len {
        return Err(IoError::InvalidFormat(
            "Geçerli bir AnvilWrite şifreli (.awdoc) dosyası değil".to_string(),
        ));
    }
    let iterations = if &blob[..6] == MAGIC_V3 {
        PBKDF2_ITERS_V3
    } else if &blob[..6] == MAGIC_V2 {
        PBKDF2_ITERS_V2
    } else {
        return Err(IoError::InvalidFormat(
            "Geçerli bir AnvilWrite şifreli (.awdoc) dosyası değil".to_string(),
        ));
    };
    let salt = &blob[6..6 + SALT_LEN];
    let iv_start = 6 + SALT_LEN;
    let iv_end = iv_start + IV_LEN;
    let mut iv = [0u8; 16];
    iv.copy_from_slice(&blob[iv_start..iv_end]);

    let mac_pos = blob.len() - TAG_LEN;
    let authenticated_part = &blob[..mac_pos];
    let expected_tag = &blob[mac_pos..];

    let mut derived = pbkdf2_hmac_sha256(password.as_bytes(), salt, iterations, 64);
    let mut enc_key = [0u8; 32];
    let mut mac_key = [0u8; 32];
    enc_key.copy_from_slice(&derived[..32]);
    mac_key.copy_from_slice(&derived[32..64]);
    zeroize_bytes(&mut derived);

    let actual_tag = hmac_sha256(&mac_key, authenticated_part);
    zeroize_bytes(&mut mac_key);
    if !constant_time_eq(&actual_tag, expected_tag) {
        zeroize_bytes(&mut enc_key);
        return Err(IoError::WrongPassword);
    }

    let mut plain = blob[iv_end..mac_pos].to_vec();
    aes256_ctr_xor(&enc_key, &iv, &mut plain);
    zeroize_bytes(&mut enc_key);
    Ok(plain)
}

/// Eski `AWENC2` (10.000 tur) biçiminde yalnızca geriye dönük uyumluluk testleri için şifreleme yardımcısı.
#[cfg(test)]
pub(crate) fn encrypt_bytes_v2_legacy(plaintext: &[u8], password: &str) -> Result<Vec<u8>, IoError> {
    let salt = generate_csprng_16()?;
    let iv = generate_csprng_16()?;
    let mut derived = pbkdf2_hmac_sha256(password.as_bytes(), &salt, PBKDF2_ITERS_V2, 64);
    let mut enc_key = [0u8; 32];
    let mut mac_key = [0u8; 32];
    enc_key.copy_from_slice(&derived[..32]);
    mac_key.copy_from_slice(&derived[32..64]);
    zeroize_bytes(&mut derived);
    let mut ciphertext = plaintext.to_vec();
    aes256_ctr_xor(&enc_key, &iv, &mut ciphertext);
    zeroize_bytes(&mut enc_key);
    let mut out =
        Vec::with_capacity(MAGIC_V2.len() + SALT_LEN + IV_LEN + ciphertext.len() + TAG_LEN);
    out.extend_from_slice(MAGIC_V2);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&iv);
    out.extend_from_slice(&ciphertext);
    let tag = hmac_sha256(&mac_key, &out);
    zeroize_bytes(&mut mac_key);
    out.extend_from_slice(&tag);
    Ok(out)
}

#[cfg(windows)]
fn generate_csprng_16() -> Result<[u8; 16], IoError> {
    use std::ffi::c_void;
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;

    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptGenRandom(
            h_algorithm: *mut c_void,
            pb_buffer: *mut u8,
            cb_buffer: u32,
            dw_flags: u32,
        ) -> i32;
    }

    let mut out = [0u8; 16];
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            out.as_mut_ptr(),
            out.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status == 0 {
        Ok(out)
    } else {
        Err(IoError::Crypto(format!(
            "BCryptGenRandom başarısız (NTSTATUS: 0x{:08X})",
            status as u32
        )))
    }
}

#[cfg(not(windows))]
fn generate_csprng_16() -> Result<[u8; 16], IoError> {
    use std::io::Read;
    let mut out = [0u8; 16];
    let mut f = std::fs::File::open("/dev/urandom")
        .map_err(|e| IoError::Crypto(format!("/dev/urandom açılamadı: {}", e)))?;
    f.read_exact(&mut out)
        .map_err(|e| IoError::Crypto(format!("/dev/urandom okunamadı: {}", e)))?;
    Ok(out)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

// ============================================================================
// FIPS-180-4 SHA-256 + RFC 2104 HMAC-SHA256 + RFC 2898 PBKDF2-HMAC-SHA256
// ============================================================================

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.chunks_exact(64) {
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let kh = sha256(key);
        k_block[..32].copy_from_slice(&kh);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Vec::with_capacity(64 + msg.len());
    let mut outer = [0u8; 64 + 32];
    for i in 0..64 {
        inner.push(k_block[i] ^ 0x36);
        outer[i] = k_block[i] ^ 0x5c;
    }
    inner.extend_from_slice(msg);
    let inner_hash = sha256(&inner);
    outer[64..].copy_from_slice(&inner_hash);
    let res = sha256(&outer);
    zeroize_bytes(&mut k_block);
    zeroize_bytes(&mut outer);
    res
}

fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32, dk_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(dk_len);
    let blocks = dk_len.div_ceil(32);
    for block_idx in 1..=(blocks as u32) {
        let mut salt_block = Vec::with_capacity(salt.len() + 4);
        salt_block.extend_from_slice(salt);
        salt_block.extend_from_slice(&block_idx.to_be_bytes());
        let mut u = hmac_sha256(password, &salt_block);
        let mut t = u;
        for _ in 1..iterations {
            u = hmac_sha256(password, &u);
            for i in 0..32 {
                t[i] ^= u[i];
            }
        }
        out.extend_from_slice(&t);
    }
    out.truncate(dk_len);
    out
}

// ============================================================================
// FIPS-197 AES-256 (14 tur) + CTR akış modu
// ============================================================================

const AES_SBOX: [u8; 256] = [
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

const RCON: [u8; 8] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80];

fn aes256_expand_key(key: &[u8; 32]) -> [[u8; 16]; 15] {
    let mut w = [[0u8; 4]; 60];
    for i in 0..8 {
        w[i] = [key[i * 4], key[i * 4 + 1], key[i * 4 + 2], key[i * 4 + 3]];
    }
    for i in 8..60 {
        let mut temp = w[i - 1];
        if i % 8 == 0 {
            temp = [
                AES_SBOX[temp[1] as usize] ^ RCON[i / 8 - 1],
                AES_SBOX[temp[2] as usize],
                AES_SBOX[temp[3] as usize],
                AES_SBOX[temp[0] as usize],
            ];
        } else if i % 8 == 4 {
            temp = [
                AES_SBOX[temp[0] as usize],
                AES_SBOX[temp[1] as usize],
                AES_SBOX[temp[2] as usize],
                AES_SBOX[temp[3] as usize],
            ];
        }
        for j in 0..4 {
            w[i][j] = w[i - 8][j] ^ temp[j];
        }
    }
    let mut rkeys = [[0u8; 16]; 15];
    for r in 0..15 {
        for c in 0..4 {
            rkeys[r][c * 4..c * 4 + 4].copy_from_slice(&w[r * 4 + c]);
        }
    }
    rkeys
}

#[inline]
fn xtime(x: u8) -> u8 {
    (x << 1) ^ (if (x & 0x80) != 0 { 0x1b } else { 0 })
}

fn aes256_encrypt_block(rkeys: &[[u8; 16]; 15], input: &[u8; 16]) -> [u8; 16] {
    let mut s = *input;
    for i in 0..16 {
        s[i] ^= rkeys[0][i];
    }
    for rk in &rkeys[1..14] {
        // SubBytes
        for b in &mut s {
            *b = AES_SBOX[*b as usize];
        }
        // ShiftRows (column-major state)
        let t = s[1];
        s[1] = s[5];
        s[5] = s[9];
        s[9] = s[13];
        s[13] = t;
        s.swap(2, 10);
        s.swap(6, 14);
        let t = s[15];
        s[15] = s[11];
        s[11] = s[7];
        s[7] = s[3];
        s[3] = t;
        // MixColumns
        for col in 0..4 {
            let idx = col * 4;
            let a0 = s[idx];
            let a1 = s[idx + 1];
            let a2 = s[idx + 2];
            let a3 = s[idx + 3];
            let xor = a0 ^ a1 ^ a2 ^ a3;
            s[idx] ^= xor ^ xtime(a0 ^ a1);
            s[idx + 1] ^= xor ^ xtime(a1 ^ a2);
            s[idx + 2] ^= xor ^ xtime(a2 ^ a3);
            s[idx + 3] ^= xor ^ xtime(a3 ^ a0);
        }
        // AddRoundKey
        for i in 0..16 {
            s[i] ^= rk[i];
        }
    }
    // Final round (SubBytes + ShiftRows + AddRoundKey)
    for b in &mut s {
        *b = AES_SBOX[*b as usize];
    }
    let t = s[1];
    s[1] = s[5];
    s[5] = s[9];
    s[9] = s[13];
    s[13] = t;
    s.swap(2, 10);
    s.swap(6, 14);
    let t = s[15];
    s[15] = s[11];
    s[11] = s[7];
    s[7] = s[3];
    s[3] = t;
    for i in 0..16 {
        s[i] ^= rkeys[14][i];
    }
    s
}

fn aes256_ctr_xor(key: &[u8; 32], iv: &[u8; 16], data: &mut [u8]) {
    let mut rkeys = aes256_expand_key(key);
    let mut counter = *iv;
    for chunk in data.chunks_mut(16) {
        let keystream = aes256_encrypt_block(&rkeys, &counter);
        for (d, k) in chunk.iter_mut().zip(keystream.iter()) {
            *d ^= *k;
        }
        // Big-endian 128-bit sayaç artırımı
        for byte in counter.iter_mut().rev() {
            let (next, overflow) = byte.overflowing_add(1);
            *byte = next;
            if !overflow {
                break;
            }
        }
    }
    for rk in &mut rkeys {
        zeroize_bytes(rk);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_awenc3_encrypt_decrypt_and_awenc2_backward_compat() {
        let secret = b"AnvilWrite Round-6 gizli belge icerigi \xC3\xA7\xC4\x9F\xC4\xB1\xC3\xB6\xC5\x9F\xC3\xBC";
        let blob1 = encrypt_bytes(secret, "Parola!2026").unwrap();
        let blob2 = encrypt_bytes(secret, "Parola!2026").unwrap();
        assert_eq!(&blob1[..6], b"AWENC3");
        // CSPRNG tuz ve IV her şifrelemede benzersiz olmalı
        assert_ne!(&blob1[6..38], &blob2[6..38]);

        let plain = decrypt_bytes(&blob1, "Parola!2026").unwrap();
        assert_eq!(plain, secret);
        assert!(matches!(
            decrypt_bytes(&blob1, "YanlisParola"),
            Err(IoError::WrongPassword)
        ));

        // Eski AWENC2 (10.000 tur) dosyaları tam geriye dönük uyumlu çözülmeli
        let legacy_v2 = encrypt_bytes_v2_legacy(secret, "EskiParola99").unwrap();
        assert_eq!(&legacy_v2[..6], b"AWENC2");
        let legacy_plain = decrypt_bytes(&legacy_v2, "EskiParola99").unwrap();
        assert_eq!(legacy_plain, secret);
    }
}
