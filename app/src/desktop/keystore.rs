//! Account encryption for desktop: AES-256-GCM with a random 32-byte key that lives in
//! the OS credential store (Windows Credential Manager, macOS Keychain, Secret Service
//! on Linux). Without a credential store everything returns `None` and the store keeps
//! the accounts in plain form in the user's private data folder.

use std::sync::Mutex;

use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::rand::{SecureRandom, SystemRandom};

const SERVICE: &str = "dev.johnnydevelops.stundo";
const USER: &str = "account-key";
const KEY_LEN: usize = 32;

#[derive(Default)]
pub struct KeyStore {
    /// The key once read or created, so the credential store is asked only once.
    key: Mutex<Option<[u8; KEY_LEN]>>,
}

impl KeyStore {
    pub fn seal(&self, data: &[u8]) -> Option<Vec<u8>> {
        let key = self.key(true)?;
        encrypt(&key, data)
    }

    pub fn unseal(&self, data: &[u8]) -> Option<Vec<u8>> {
        let key = self.key(false)?;
        let plain = decrypt(&key, data);
        if plain.is_none() {
            log::warn!("keystore: sealed data does not match the stored key");
        }
        plain
    }

    /// The cached key, else the one in the credential store; creates and saves a new
    /// one if `create` is set and none exists yet.
    fn key(&self, create: bool) -> Option<[u8; KEY_LEN]> {
        // Escape hatch (and test hook) for systems with a broken credential store.
        if std::env::var_os("STUNDO_NO_KEYRING").is_some() {
            return None;
        }
        let mut cached = self.key.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(k) = *cached {
            return Some(k);
        }
        // The credential store backends block (D-Bus, Security framework, Win32), and
        // some of them dislike being called from inside an async runtime; a short-lived
        // thread keeps them away from whatever thread the caller is on.
        let key = std::thread::spawn(move || load_or_create(create))
            .join()
            .unwrap_or_else(|_| {
                log::warn!("keystore: credential store access panicked");
                None
            })?;
        *cached = Some(key);
        Some(key)
    }
}

fn load_or_create(create: bool) -> Option<[u8; KEY_LEN]> {
    let entry = match keyring::Entry::new(SERVICE, USER) {
        Ok(e) => e,
        Err(e) => {
            log::warn!("keystore: no OS credential store ({e}); accounts are stored unencrypted");
            return None;
        }
    };
    match entry.get_secret() {
        Ok(k) if k.len() == KEY_LEN => {
            let mut key = [0u8; KEY_LEN];
            key.copy_from_slice(&k);
            Some(key)
        }
        Ok(k) => {
            log::warn!(
                "keystore: stored key has {} bytes, expected {KEY_LEN}",
                k.len()
            );
            None
        }
        Err(keyring::Error::NoEntry) if create => {
            let mut key = [0u8; KEY_LEN];
            SystemRandom::new().fill(&mut key).ok()?;
            match entry.set_secret(&key) {
                Ok(()) => {
                    log::info!("keystore: created a new account key in the OS credential store");
                    Some(key)
                }
                Err(e) => {
                    log::warn!(
                        "keystore: could not save a key ({e}); accounts are stored unencrypted"
                    );
                    None
                }
            }
        }
        Err(keyring::Error::NoEntry) => {
            log::warn!("keystore: no account key in the OS credential store");
            None
        }
        Err(e) => {
            log::warn!(
                "keystore: credential store unavailable ({e}); accounts are stored unencrypted"
            );
            None
        }
    }
}

/// `nonce (12 bytes) || ciphertext || tag (16 bytes)`
fn encrypt(key: &[u8; KEY_LEN], data: &[u8]) -> Option<Vec<u8>> {
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).ok()?);
    let mut nonce = [0u8; NONCE_LEN];
    SystemRandom::new().fill(&mut nonce).ok()?;
    let mut buf = data.to_vec();
    key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut buf)
        .ok()?;
    let mut out = Vec::with_capacity(NONCE_LEN + buf.len());
    out.extend_from_slice(&nonce);
    out.extend(buf);
    Some(out)
}

fn decrypt(key: &[u8; KEY_LEN], data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < NONCE_LEN {
        return None;
    }
    let (nonce, rest) = data.split_at(NONCE_LEN);
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).ok()?);
    let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
    let mut buf = rest.to_vec();
    let plain = key.open_in_place(nonce, Aad::empty(), &mut buf).ok()?;
    Some(plain.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let key = [7u8; KEY_LEN];
        let data = b"{\"accounts\":[]}";
        let sealed = encrypt(&key, data).unwrap();
        assert_eq!(sealed.len(), NONCE_LEN + data.len() + 16);
        assert_ne!(&sealed[NONCE_LEN..NONCE_LEN + data.len()], data);
        assert_eq!(decrypt(&key, &sealed).unwrap(), data);
        // A wrong key or tampered data fail instead of returning garbage.
        assert!(decrypt(&[8u8; KEY_LEN], &sealed).is_none());
        let mut bad = sealed.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(decrypt(&key, &bad).is_none());
        assert!(decrypt(&key, b"short").is_none());
    }
}
