//! One-time, read-only import of the login-Keychain identity used by older macOS builds.
//! The caller holds the trust lock and has already established that identity.key is absent.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, ensure};
use iroh::SecretKey;

use super::{MAX_STATE_BYTES, Role, STATE_FILE, secure};

#[cfg(target_os = "macos")]
pub(super) use security::read_item;

const MARKER_FILE: &str = "identity.id";
const MARKER_MAGIC: &[u8] = b"baku.farm.identity-marker.v1\n";
const MARKER_LEN: usize = 16;
const MAX_MARKER_BYTES: usize = MARKER_MAGIC.len() + 2 * MARKER_LEN + 1;
const PAYLOAD_MAGIC: &[u8] = b"baku.farm.keychain-key.v1\n";
const ACCOUNT_DOMAIN: &[u8] = b"baku/farm/keychain-account/v1\0";

pub(super) fn migrate(
    dir: &Path,
    role: Role,
    read: impl FnOnce(&str) -> Result<Vec<u8>> + Send + 'static,
) -> Result<Option<SecretKey>> {
    let Some(bytes) = secure::read(dir, MARKER_FILE, MAX_MARKER_BYTES)? else {
        return Ok(None);
    };
    let marker = parse_marker(&bytes)?;
    let account = account_for(&marker, dir)?;
    let payload = bounded_read(account, read, Duration::from_secs(5)).with_context(|| {
        format!(
            "Cannot migrate the legacy farm identity without Keychain interaction. \
         Run `security unlock-keychain` and retry. If access is still denied or the item is \
         missing, stop the broker, back up and move aside identity.id and workers.json in {}, \
         then re-pair with a new invitation and `ba worker join`",
            dir.display()
        )
    })?;
    let key = super::parse_key(&payload, PAYLOAD_MAGIC)
        .context("invalid legacy farm identity in the login Keychain")?;
    // Do not commit an unrelated key or retire the marker on a mismatched/corrupt store.
    if let Some(state) = secure::read(dir, STATE_FILE, MAX_STATE_BYTES)? {
        super::parse_state(&state, dir, role, key.public())?;
    }
    let stored = super::create_key(dir, &key)?;
    std::fs::remove_file(dir.join(MARKER_FILE)).context("remove migrated identity.id")?;
    Ok(Some(stored))
}

/// Security.framework is synchronous. Even an unresponsive securityd must not hold up startup.
/// The lookup thread owns no trust files or lock and cannot commit a late result.
fn bounded_read(
    account: String,
    read: impl FnOnce(&str) -> Result<Vec<u8>> + Send + 'static,
    timeout: Duration,
) -> Result<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new().spawn(move || {
        let _ = tx.send(read(&account));
    })?;
    rx.recv_timeout(timeout)
        .context("waiting for the non-interactive Keychain lookup")?
}

fn parse_marker(bytes: &[u8]) -> Result<[u8; MARKER_LEN]> {
    ensure!(
        bytes.len() == MAX_MARKER_BYTES,
        "the identity marker has {} bytes, expected {MAX_MARKER_BYTES}",
        bytes.len()
    );
    ensure!(
        bytes.starts_with(MARKER_MAGIC),
        "the identity marker has a foreign header"
    );
    ensure!(
        bytes.last() == Some(&b'\n'),
        "the identity marker is not newline-terminated"
    );
    let text = &bytes[MARKER_MAGIC.len()..MAX_MARKER_BYTES - 1];
    let decoded = hex::decode(text).map_err(|_| anyhow!("the identity marker is not hex"))?;
    decoded
        .as_slice()
        .try_into()
        .map_err(|_| anyhow!("the identity marker is truncated"))
}

/// The Keychain account: this installation marker plus the canonical directory. The path is
/// hashed, not stored, and keeps two roots (or a copy at another path) from sharing a key.
fn account_for(marker: &[u8; MARKER_LEN], dir: &Path) -> Result<String> {
    let canonical = std::fs::canonicalize(dir)
        .with_context(|| format!("resolve the farm trust directory {}", dir.display()))?;
    let mut input =
        Vec::with_capacity(ACCOUNT_DOMAIN.len() + MARKER_LEN + canonical.as_os_str().len());
    input.extend_from_slice(ACCOUNT_DOMAIN);
    input.extend_from_slice(marker);
    input.extend_from_slice(canonical.as_os_str().as_encoded_bytes());
    let digest = crate::sha256(&input);
    Ok(format!(
        "v1.{}.{}",
        hex::encode(marker),
        hex::encode(&digest[..16])
    ))
}

#[cfg(target_os = "macos")]
mod security {
    use std::ffi::{CString, c_char, c_void};
    use std::sync::Mutex;

    use anyhow::{Result, anyhow, bail, ensure};

    const SERVICE: &str = "baku.farm.identity.v1";
    const MAX_PAYLOAD_BYTES: usize = super::PAYLOAD_MAGIC.len() + super::super::KEY_SECRET_LEN + 32;

    // The login Keychain may ignore kSecUseAuthenticationUIFail. Disable legacy interaction
    // as well, serializing the process-wide setting across concurrent farm roots. Never queue
    // behind a lookup that may already have timed out.
    fn copy_without_ui(query: &Cf) -> Result<Cf> {
        static INTERACTION: Mutex<()> = Mutex::new(());
        let _guard = INTERACTION
            .try_lock()
            .map_err(|_| anyhow!("Keychain lookup busy"))?;
        let mut previous = 0;
        let mut result = std::ptr::null();
        // SAFETY: the Boolean and result are writable out parameters. The query is a live
        // dictionary. No fallible Rust operations intervene before restoring the setting.
        let status = unsafe {
            check(SecKeychainGetUserInteractionAllowed(&mut previous))?;
            check(SecKeychainSetUserInteractionAllowed(0))?;
            let status = SecItemCopyMatching(query.raw(), &mut result);
            let _ = SecKeychainSetUserInteractionAllowed(previous);
            status
        };
        check(status)?;
        // SAFETY: on success the copy returns a retained reference.
        unsafe { Cf::adopt(result, "read the legacy farm identity") }
    }

    fn check(status: OsStatus) -> Result<()> {
        match status {
            0 => Ok(()),
            -25300 => bail!("legacy farm identity not found in the login Keychain"),
            -25308 => bail!("Keychain interaction not allowed (errSecInteractionNotAllowed)"),
            -25293 => bail!("Keychain access denied (errSecAuthFailed)"),
            _ => bail!("Keychain lookup failed (OSStatus {status})"),
        }
    }

    pub(crate) fn read_item(account: &str) -> Result<Vec<u8>> {
        let service = cf_string(SERVICE)?;
        let account = cf_string(account)?;
        // SAFETY: the two arrays have equal lengths; both owned strings and all framework
        // constants live through the copy. The dictionary retains its entries.
        let query = unsafe {
            let keys = [
                kSecClass,
                kSecAttrService,
                kSecAttrAccount,
                kSecMatchLimit,
                kSecReturnData,
                kSecUseAuthenticationUI,
            ];
            let values = [
                kSecClassGenericPassword,
                service.raw(),
                account.raw(),
                kSecMatchLimitOne,
                kCFBooleanTrue,
                kSecUseAuthenticationUIFail,
            ];
            let dict = CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                keys.len() as CfIndex,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            );
            Cf::adopt(dict, "build the legacy Keychain query")?
        };
        let value = copy_without_ui(&query)?;
        // SAFETY: both calls take the live value returned above.
        let is_data = unsafe { CFGetTypeID(value.raw()) == CFDataGetTypeID() };
        ensure!(
            is_data,
            "the farm identity Keychain item does not hold data; refusing to use it"
        );
        // SAFETY: the value is CFData, so its length and byte pointer are valid while `value` lives.
        let length = unsafe { CFDataGetLength(value.raw()) };
        let length = usize::try_from(length)
            .ok()
            .filter(|length| (1..=MAX_PAYLOAD_BYTES).contains(length))
            .ok_or_else(|| {
                anyhow!("the farm identity Keychain item has an invalid length; refusing to use it")
            })?;
        // SAFETY: nonzero length was checked, so the pointer addresses `length` bytes.
        let source = unsafe { CFDataGetBytePtr(value.raw()) };
        ensure!(
            !source.is_null(),
            "the farm identity Keychain item has no bytes"
        );
        let mut bytes = vec![0u8; length];
        // SAFETY: `source` addresses `length` initialized bytes and `bytes` has room for them.
        unsafe { std::ptr::copy_nonoverlapping(source, bytes.as_mut_ptr(), length) };
        Ok(bytes)
    }

    fn cf_string(text: &str) -> Result<Cf> {
        let text =
            CString::new(text).map_err(|_| anyhow!("a Keychain attribute contains a NUL byte"))?;
        // SAFETY: a NUL-terminated C string and the UTF-8 encoding constant.
        let value = unsafe { CFStringCreateWithCString(std::ptr::null(), text.as_ptr(), UTF8) };
        // SAFETY: a create function returns a retained value this guard owns.
        unsafe { Cf::adopt(value, "create a Keychain attribute string") }
    }

    /// A retained CoreFoundation value. Construct only through [`Cf::adopt`], which takes ownership
    /// of one reference; borrowed framework constants must never be wrapped.
    struct Cf(CfRef);

    impl Cf {
        /// # Safety
        ///
        /// `value` must be either null or a live object that this scope owns one reference to.
        unsafe fn adopt(value: CfRef, what: &str) -> Result<Self> {
            if value.is_null() {
                bail!("{what}: CoreFoundation returned no value");
            }
            Ok(Self(value))
        }

        fn raw(&self) -> CfRef {
            self.0
        }
    }

    impl Drop for Cf {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: this guard owns exactly one reference to the object.
                unsafe { CFRelease(self.0) };
            }
        }
    }

    type OsStatus = i32;
    type CfRef = *const c_void;
    type CFStringRef = CfRef;
    type CfIndex = isize;
    const UTF8: u32 = 0x0800_0100;

    /// `CFDictionaryKeyCallBacks`. Only the real type callbacks are used; the fields are declared
    /// so their layout matches the C struct.
    #[repr(C)]
    struct DictionaryKeyCallbacks {
        version: CfIndex,
        retain: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> *const c_void>,
        release: Option<unsafe extern "C" fn(*const c_void, *const c_void)>,
        describe: Option<unsafe extern "C" fn(*const c_void) -> CFStringRef>,
        equal: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> u8>,
        hash: Option<unsafe extern "C" fn(*const c_void) -> usize>,
    }

    /// `CFDictionaryValueCallBacks`: values are not hashed, so this struct is one field shorter.
    #[repr(C)]
    struct DictionaryValueCallbacks {
        version: CfIndex,
        retain: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> *const c_void>,
        release: Option<unsafe extern "C" fn(*const c_void, *const c_void)>,
        describe: Option<unsafe extern "C" fn(*const c_void) -> CFStringRef>,
        equal: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> u8>,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(
            allocator: CfRef,
            text: *const c_char,
            encoding: u32,
        ) -> CFStringRef;
        fn CFDataGetLength(data: CfRef) -> CfIndex;
        fn CFDataGetBytePtr(data: CfRef) -> *const u8;
        fn CFDataGetTypeID() -> usize;
        fn CFGetTypeID(value: CfRef) -> usize;
        fn CFDictionaryCreate(
            allocator: CfRef,
            keys: *const CfRef,
            values: *const CfRef,
            count: CfIndex,
            key_callbacks: *const DictionaryKeyCallbacks,
            value_callbacks: *const DictionaryValueCallbacks,
        ) -> CfRef;
        fn CFRelease(value: CfRef);

        static kCFBooleanTrue: CfRef;
        static kCFTypeDictionaryKeyCallBacks: DictionaryKeyCallbacks;
        static kCFTypeDictionaryValueCallBacks: DictionaryValueCallbacks;
    }

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        fn SecKeychainGetUserInteractionAllowed(state: *mut u8) -> OsStatus;
        fn SecKeychainSetUserInteractionAllowed(state: u8) -> OsStatus;
        fn SecItemCopyMatching(query: CfRef, result: *mut CfRef) -> OsStatus;

        static kSecClass: CFStringRef;
        static kSecClassGenericPassword: CFStringRef;
        static kSecAttrService: CFStringRef;
        static kSecAttrAccount: CFStringRef;
        static kSecMatchLimit: CFStringRef;
        static kSecMatchLimitOne: CFStringRef;
        static kSecReturnData: CFStringRef;
        static kSecUseAuthenticationUI: CFStringRef;
        static kSecUseAuthenticationUIFail: CFStringRef;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trust::{KEY_FILE, Trust, load_or_create_key};
    use std::os::unix::fs::PermissionsExt;

    fn encode_marker(marker: &[u8; MARKER_LEN]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(MAX_MARKER_BYTES);
        bytes.extend_from_slice(MARKER_MAGIC);
        bytes.extend_from_slice(hex::encode(marker).as_bytes());
        bytes.push(b'\n');
        bytes
    }

    fn legacy(root: &Path) -> SecretKey {
        let mut worker = Trust::open(root, Role::Worker).unwrap();
        let home = SecretKey::generate().public();
        worker.pin(iroh::EndpointAddr::new(home)).unwrap();
        worker.paired(home).unwrap();
        let key = worker.key();
        drop(worker);
        std::fs::remove_file(root.join(KEY_FILE)).unwrap();
        secure::create_new(root, MARKER_FILE, &encode_marker(&[1; MARKER_LEN])).unwrap();
        key
    }

    fn payload(key: &SecretKey) -> Vec<u8> {
        let mut bytes = PAYLOAD_MAGIC.to_vec();
        bytes.extend_from_slice(&key.to_bytes());
        bytes.extend_from_slice(&crate::sha256(&bytes));
        bytes
    }

    fn open(
        root: &Path,
        read: impl FnOnce(&str) -> Result<Vec<u8>> + Send + 'static,
    ) -> Result<Trust> {
        Trust::open_with(root, Role::Worker, |dir| {
            load_or_create_key(dir, || migrate(dir, Role::Worker, read))
        })
    }

    #[test]
    fn fresh_and_file_backed_installs_skip_keychain() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let no_query = |_: &str| -> Result<Vec<u8>> { panic!("unexpected Keychain read") };
        let id = open(root, no_query).unwrap().id();
        assert!(!root.join(MARKER_FILE).exists());
        assert_eq!(
            root.join(KEY_FILE).metadata().unwrap().permissions().mode() & 0o777,
            0o600
        );
        // A crash after the durable key write can leave even a stale marker next to the key.
        secure::create_new(root, MARKER_FILE, b"stale").unwrap();
        assert_eq!(open(root, no_query).unwrap().id(), id);
    }

    #[test]
    fn migrates_once_preserving_worker_and_pairing() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let key = legacy(root);
        let expected = account_for(&[1; MARKER_LEN], root).unwrap();
        let bytes = payload(&key);
        let worker = open(root, move |account| {
            assert_eq!(account, expected);
            Ok(bytes)
        })
        .unwrap();
        assert_eq!(worker.id(), key.public());
        assert_eq!(worker.peers().len(), 1);
        assert!(!root.join(MARKER_FILE).exists());
        assert_eq!(
            root.join(KEY_FILE).metadata().unwrap().permissions().mode() & 0o777,
            0o600
        );
        drop(worker);
        assert_eq!(Trust::open(root, Role::Worker).unwrap().id(), key.public());
    }

    #[test]
    fn denied_missing_corrupt_and_mismatched_items_preserve_legacy_store() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let key = legacy(root);
        let state = std::fs::read(root.join(STATE_FILE)).unwrap();
        for reason in [
            "errSecInteractionNotAllowed",
            "errSecAuthFailed",
            "errSecItemNotFound",
        ] {
            let error = open(root, move |_| Err(anyhow!(reason))).unwrap_err();
            assert!(error.to_string().contains("security unlock-keychain"));
            assert!(error.to_string().contains("ba worker join"));
            assert_eq!(error.root_cause().to_string(), reason);
        }
        let mut corrupt = payload(&key);
        corrupt[PAYLOAD_MAGIC.len()] ^= 1;
        assert!(open(root, move |_| Ok(corrupt)).is_err());
        assert!(open(root, |_| Ok(payload(&SecretKey::generate()))).is_err());
        assert!(!root.join(KEY_FILE).exists());
        assert!(root.join(MARKER_FILE).exists());
        assert_eq!(std::fs::read(root.join(STATE_FILE)).unwrap(), state);
    }

    #[test]
    fn stalled_lookup_times_out_without_waiting_for_the_reader() {
        let (tx, rx) = std::sync::mpsc::channel();
        let error = bounded_read(
            String::new(),
            move |_| Ok(rx.recv().unwrap()),
            Duration::from_millis(20),
        )
        .unwrap_err();
        assert_eq!(
            error.downcast_ref::<std::sync::mpsc::RecvTimeoutError>(),
            Some(&std::sync::mpsc::RecvTimeoutError::Timeout)
        );
        tx.send(Vec::new()).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn absent_item_fails_headlessly_in_security_framework() {
        let tmp = tempfile::tempdir().unwrap();
        secure::prepare_dir(tmp.path()).unwrap();
        secure::create_new(tmp.path(), MARKER_FILE, &encode_marker(&crate::random())).unwrap();
        let error = Trust::open(tmp.path(), Role::Worker).unwrap_err();
        let cause = error.root_cause().to_string();
        assert!(
            cause.contains("not found")
                || cause.contains("errSecInteractionNotAllowed")
                || cause.contains("errSecAuthFailed"),
            "{error:#}"
        );
        assert!(!tmp.path().join(KEY_FILE).exists());
    }

    fn marker(byte: u8) -> [u8; MARKER_LEN] {
        [byte; MARKER_LEN]
    }

    #[test]
    fn marker_roundtrip() {
        let id = marker(0x5a);
        assert_eq!(parse_marker(&encode_marker(&id)).unwrap(), id);
    }

    #[test]
    fn marker_rejects_malformed_bytes() {
        let good = encode_marker(&marker(1));
        assert!(parse_marker(&[]).is_err());
        assert!(parse_marker(&good[..good.len() - 1]).is_err());
        let mut foreign = good.clone();
        foreign[0] = b'x';
        assert!(parse_marker(&foreign).is_err());
        let mut not_hex = good;
        not_hex[MARKER_MAGIC.len()] = b'z';
        assert!(parse_marker(&not_hex).is_err());
        assert_eq!(encode_marker(&marker(1)).len(), MAX_MARKER_BYTES);
    }

    #[test]
    fn account_binds_marker_and_directory() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let one = account_for(&marker(1), first.path()).unwrap();
        let same = account_for(&marker(1), first.path()).unwrap();
        let other_marker = account_for(&marker(2), first.path()).unwrap();
        let other_dir = account_for(&marker(1), second.path()).unwrap();
        assert_eq!(one, same);
        assert_ne!(one, other_marker);
        assert_ne!(one, other_dir);
        assert!(!one.contains(first.path().to_string_lossy().as_ref()));
    }
}
