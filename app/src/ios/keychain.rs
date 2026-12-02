//! Sealing for the saved logins: AES-256-GCM with a random key that lives in the
//! Keychain (generic password, readable after the first unlock, never leaves the
//! device: not in backups restored elsewhere, not in iCloud Keychain).
//!
//! Sealed format: 12-byte nonce ‖ ciphertext ‖ 16-byte tag.

use std::sync::Mutex;

use core_foundation::base::{CFType, CFTypeRef, OSStatus, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::data::{CFData, CFDataRef};
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::string::{CFString, CFStringRef};
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::rand::{SecureRandom, SystemRandom};

const SERVICE: &str = "dev.johnnydevelops.stundo";
const ACCOUNT: &str = "account-key";
const KEY_LEN: usize = 32;

const ERR_SEC_SUCCESS: OSStatus = 0;
const ERR_SEC_ITEM_NOT_FOUND: OSStatus = -25300;
const ERR_SEC_DUPLICATE_ITEM: OSStatus = -25299;

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecClass: CFStringRef;
    static kSecClassGenericPassword: CFStringRef;
    static kSecAttrService: CFStringRef;
    static kSecAttrAccount: CFStringRef;
    static kSecAttrAccessible: CFStringRef;
    static kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly: CFStringRef;
    static kSecAttrSynchronizable: CFStringRef;
    static kSecValueData: CFStringRef;
    static kSecReturnData: CFStringRef;
    static kSecMatchLimit: CFStringRef;
    static kSecMatchLimitOne: CFStringRef;

    fn SecItemAdd(attributes: CFDictionaryRef, result: *mut CFTypeRef) -> OSStatus;
    fn SecItemCopyMatching(query: CFDictionaryRef, result: *mut CFTypeRef) -> OSStatus;
}

/// The key, once read from (or written to) the Keychain.
static KEY: Mutex<Option<[u8; KEY_LEN]>> = Mutex::new(None);

fn cf(s: CFStringRef) -> CFType {
    // SAFETY: the Security framework's constants are valid, immortal CFStrings.
    unsafe { CFString::wrap_under_get_rule(s) }.as_CFType()
}

fn item_query() -> Vec<(CFType, CFType)> {
    // SAFETY: reading extern statics provided by Security.framework.
    unsafe {
        vec![
            (cf(kSecClass), cf(kSecClassGenericPassword)),
            (cf(kSecAttrService), CFString::new(SERVICE).as_CFType()),
            (cf(kSecAttrAccount), CFString::new(ACCOUNT).as_CFType()),
        ]
    }
}

/// Reads the stored key. `Err` carries the Keychain status for anything other than
/// "found" (notably `errSecItemNotFound`).
fn read_key() -> Result<[u8; KEY_LEN], OSStatus> {
    let mut query = item_query();
    // SAFETY: as above.
    unsafe {
        query.push((cf(kSecReturnData), CFBoolean::true_value().as_CFType()));
        query.push((cf(kSecMatchLimit), cf(kSecMatchLimitOne)));
    }
    let query = CFDictionary::from_CFType_pairs(&query);
    let mut result: CFTypeRef = std::ptr::null();
    // SAFETY: valid dictionary; on success `result` is a +1 CFData we take over.
    let status = unsafe { SecItemCopyMatching(query.as_concrete_TypeRef(), &mut result) };
    if status != ERR_SEC_SUCCESS {
        return Err(status);
    }
    if result.is_null() {
        return Err(ERR_SEC_ITEM_NOT_FOUND);
    }
    let data = unsafe { CFData::wrap_under_create_rule(result as CFDataRef) };
    data.bytes().try_into().map_err(|_| {
        log::warn!("keychain key has the wrong length ({})", data.len());
        ERR_SEC_ITEM_NOT_FOUND
    })
}

fn add_key(key: &[u8; KEY_LEN]) -> OSStatus {
    let mut attrs = item_query();
    // SAFETY: as above.
    unsafe {
        attrs.push((
            cf(kSecAttrAccessible),
            cf(kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly),
        ));
        attrs.push((
            cf(kSecAttrSynchronizable),
            CFBoolean::false_value().as_CFType(),
        ));
        attrs.push((cf(kSecValueData), CFData::from_buffer(key).as_CFType()));
    }
    let attrs = CFDictionary::from_CFType_pairs(&attrs);
    // SAFETY: valid dictionary, no result requested.
    unsafe { SecItemAdd(attrs.as_concrete_TypeRef(), std::ptr::null_mut()) }
}

/// The sealing key. With `create`, a missing key is generated and stored; never
/// replaces an existing one (a concurrent add loses to the stored key).
fn key(create: bool) -> Option<[u8; KEY_LEN]> {
    let mut cached = KEY.lock().ok()?;
    if let Some(k) = *cached {
        return Some(k);
    }
    let key = match read_key() {
        Ok(k) => k,
        Err(ERR_SEC_ITEM_NOT_FOUND) if create => {
            let mut k = [0u8; KEY_LEN];
            SystemRandom::new().fill(&mut k).ok()?;
            match add_key(&k) {
                ERR_SEC_SUCCESS => k,
                ERR_SEC_DUPLICATE_ITEM => read_key().ok()?,
                status => {
                    log::warn!("could not store the keychain key: {status}");
                    return None;
                }
            }
        }
        Err(ERR_SEC_ITEM_NOT_FOUND) => return None,
        Err(status) => {
            log::warn!("could not read the keychain key: {status}");
            return None;
        }
    };
    *cached = Some(key);
    Some(key)
}

fn cipher(key: &[u8; KEY_LEN]) -> Option<LessSafeKey> {
    Some(LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).ok()?))
}

pub fn seal(data: &[u8]) -> Option<Vec<u8>> {
    let cipher = cipher(&key(true)?)?;
    let mut nonce = [0u8; NONCE_LEN];
    SystemRandom::new().fill(&mut nonce).ok()?;
    let mut buf = data.to_vec();
    cipher
        .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut buf)
        .ok()?;
    let mut out = Vec::with_capacity(NONCE_LEN + buf.len());
    out.extend_from_slice(&nonce);
    out.extend(buf);
    Some(out)
}

pub fn unseal(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < NONCE_LEN {
        return None;
    }
    let cipher = cipher(&key(false)?)?;
    let (nonce, sealed) = data.split_at(NONCE_LEN);
    let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
    let mut buf = sealed.to_vec();
    let plain = cipher.open_in_place(nonce, Aad::empty(), &mut buf).ok()?;
    Some(plain.to_vec())
}
