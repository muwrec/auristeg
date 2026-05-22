use aes_gcm::aead::{Aead, KeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Nonce};
use rand::Rng;
use rand_chacha::ChaCha20Rng;
use rand_core::{RngCore, SeedableRng};
use sha2::{Digest, Sha256};

pub const NONCE_LEN: usize = 12;
pub const TAG_LEN: usize = 16;
pub const KEY_LEN: usize = 32;

pub fn hash_password(password: &str) -> [u8; KEY_LEN] {
    let mut hasher = Sha256::new();
    hasher.update(password.as_bytes());
    let result = hasher.finalize();
    let mut key = [0u8; KEY_LEN];
    key.copy_from_slice(&result);
    key
}

pub fn derive_subkey(master: &[u8; KEY_LEN], label: &[u8]) -> [u8; KEY_LEN] {
    let mut hasher = Sha256::new();
    hasher.update(label);
    hasher.update(master);
    let result = hasher.finalize();
    let mut subkey = [0u8; KEY_LEN];
    subkey.copy_from_slice(&result);
    subkey
}

pub fn encrypt(
    key: &[u8; KEY_LEN],
    plaintext: &[u8],
) -> Result<(Vec<u8>, [u8; NONCE_LEN], [u8; TAG_LEN]), anyhow::Error> {
    let cipher =
        Aes256Gcm::new_from_slice(key).map_err(|e| anyhow::anyhow!("AES init: {}", e))?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext_with_tag = cipher
        .encrypt(nonce, plaintext)
        .map_err(|e| anyhow::anyhow!("AES encrypt: {}", e))?;

    let tag_offset = ciphertext_with_tag.len() - TAG_LEN;
    let ciphertext = ciphertext_with_tag[..tag_offset].to_vec();
    let mut tag = [0u8; TAG_LEN];
    tag.copy_from_slice(&ciphertext_with_tag[tag_offset..]);

    Ok((ciphertext, nonce_bytes, tag))
}

pub fn decrypt(
    key: &[u8; KEY_LEN],
    ciphertext: &[u8],
    nonce_bytes: &[u8; NONCE_LEN],
    tag: &[u8; TAG_LEN],
) -> Result<Vec<u8>, anyhow::Error> {
    let cipher =
        Aes256Gcm::new_from_slice(key).map_err(|_| anyhow::anyhow!("Decryption failed"))?;
    let nonce = Nonce::from_slice(nonce_bytes);

    let mut combined = ciphertext.to_vec();
    combined.extend_from_slice(tag);

    let plaintext = cipher
        .decrypt(nonce, combined.as_ref())
        .map_err(|_| anyhow::anyhow!("Decryption failed: invalid key or corrupted data"))?;

    Ok(plaintext)
}

pub fn seed_from_key(key: &[u8; KEY_LEN]) -> ChaCha20Rng {
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&key[..32]);
    ChaCha20Rng::from_seed(seed)
}

/// Derive a random Wet Paper Code matrix H (k×n) over GF(2) from seed.
/// For n=4 stego bits, k=3 message bits: returns 3 rows of 4 bits each.
/// Ensures full row rank by rejecting zero rows.
pub fn derive_wet_paper_matrix(seed: &[u8; 32], k: usize, n: usize) -> Vec<Vec<u8>> {
    let mut rng = ChaCha20Rng::from_seed(*seed);
    let mut matrix = Vec::with_capacity(k);
    for _ in 0..k {
        let mut row;
        loop {
            row = Vec::with_capacity(n);
            for _ in 0..n {
                row.push(rng.gen::<u8>() & 1);
            }
            // Reject zero rows (would make matrix rank-deficient)
            if row.iter().any(|&b| b != 0) {
                break;
            }
        }
        matrix.push(row);
    }
    matrix
}

/// Solve H·s = msg over GF(2) by brute-forcing all 2^n candidates.
/// Returns the stego vector closest to `cover` in Hamming distance.
pub fn wet_paper_encode(cover: &[u8; 4], msg: &[u8; 3], h: &[Vec<u8>]) -> [u8; 4] {
    let n = 4;
    let k = 3;
    let mut best_s = *cover;
    let mut best_dist = u32::MAX;

    for v in 0u8..(1 << n) {
        let s = [(v >> 0) & 1, (v >> 1) & 1, (v >> 2) & 1, (v >> 3) & 1];

        // Compute H·s over GF(2)
        let mut syndrome = vec![0u8; k];
        for i in 0..k {
            let mut bit = 0u8;
            for j in 0..n {
                bit ^= h[i][j] & s[j];
            }
            syndrome[i] = bit;
        }

        if syndrome[0] == msg[0] && syndrome[1] == msg[1] && syndrome[2] == msg[2] {
            let dist: u32 = (s[0] ^ cover[0]) as u32 + (s[1] ^ cover[1]) as u32 + (s[2] ^ cover[2]) as u32 + (s[3] ^ cover[3]) as u32;
            if dist < best_dist {
                best_dist = dist;
                best_s = s;
            }
        }
    }
    best_s
}

/// Decode message from stego vector using the same H matrix.
pub fn wet_paper_decode(stego: &[u8; 4], h: &[Vec<u8>]) -> [u8; 3] {
    let k = 3;
    let mut msg = [0u8; 3];
    for i in 0..k {
        let mut bit = 0u8;
        for j in 0..4 {
            bit ^= h[i][j] & stego[j];
        }
        msg[i] = bit;
    }
    msg
}

/// Generate a random permutation of [0,1,2,3] from seed.
/// Used to randomize which physical bit position maps to which logical bit.
pub fn derive_bit_permutation(seed: &[u8; 32]) -> [usize; 4] {
    let mut rng = ChaCha20Rng::from_seed(*seed);
    let mut perm = [0usize, 1, 2, 3];
    // Fisher-Yates shuffle
    for i in (1..4).rev() {
        let j = rng.gen_range(0..=i);
        perm.swap(i, j);
    }
    perm
}

pub fn decrypt_padded(
    key: &[u8; KEY_LEN],
    padded_payload: &[u8],
) -> Result<Vec<u8>, anyhow::Error> {
    if padded_payload.len() < NONCE_LEN + 4 + TAG_LEN {
        anyhow::bail!("Decryption failed");
    }

    let nonce: [u8; NONCE_LEN] = padded_payload[..NONCE_LEN].try_into().unwrap();
    let plaintext_len = u32::from_le_bytes(
        padded_payload[NONCE_LEN..NONCE_LEN + 4].try_into().unwrap(),
    ) as usize;

    let ct_start = NONCE_LEN + 4;
    let ct_end = ct_start + plaintext_len;
    let tag_start = ct_end;
    let tag_end = tag_start + TAG_LEN;

    if tag_end > padded_payload.len() {
        anyhow::bail!("Decryption failed");
    }

    let ciphertext = &padded_payload[ct_start..ct_end];
    let tag: [u8; TAG_LEN] = padded_payload[tag_start..tag_end].try_into().unwrap();

    decrypt(key, ciphertext, &nonce, &tag)
}

pub fn pad_to_length(rng: &mut ChaCha20Rng, target_len: usize) -> Vec<u8> {
    let mut padding = vec![0u8; target_len];
    rng.fill_bytes(&mut padding);
    padding
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hash_password() {
        let key = hash_password("test_password");
        assert_eq!(key.len(), KEY_LEN);
        let key2 = hash_password("test_password");
        assert_eq!(key, key2);
        let key3 = hash_password("different");
        assert_ne!(key, key3);
    }

    #[test]
    fn test_encrypt_decrypt_roundtrip() {
        let password = "my_secure_password";
        let key = hash_password(password);
        let plaintext = b"Hello, steganography!";

        let (ciphertext, nonce, tag) = encrypt(&key, plaintext).unwrap();
        let decrypted = decrypt(&key, &ciphertext, &nonce, &tag).unwrap();

        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_decrypt_wrong_key_fails() {
        let key1 = hash_password("correct");
        let key2 = hash_password("wrong");
        let plaintext = b"secret data";

        let (ciphertext, nonce, tag) = encrypt(&key1, plaintext).unwrap();
        let result = decrypt(&key2, &ciphertext, &nonce, &tag);

        assert!(result.is_err());
    }

    #[test]
    fn test_seed_deterministic() {
        let key = hash_password("password");
        let mut rng1 = seed_from_key(&key);
        let mut rng2 = seed_from_key(&key);
        let mut buf1 = vec![0u8; 100];
        let mut buf2 = vec![0u8; 100];
        rng1.fill_bytes(&mut buf1);
        rng2.fill_bytes(&mut buf2);
        assert_eq!(buf1, buf2);
    }

    #[test]
    fn test_pad_to_length() {
        let key = hash_password("password");
        let mut rng = seed_from_key(&key);
        let padding = pad_to_length(&mut rng, 256);
        assert_eq!(padding.len(), 256);
    }
}
