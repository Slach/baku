use super::*;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};

// Public checksums and signature from dev-39. Use the installed trust anchor
// in tests too: a forged manifest can change *every* unsigned hash.
const SUMS: &str = include_str!("dev39.sums");
const SIGNATURE: &str = "5850a53fb436e58c1a95f8cf7ab159c2afcf6404bb2d3c89a00a0b00cd26f6128c9a6eae1551949f581eed031f31056c49e3ad3627e0922b90358f571949f60c";

fn source(bad_signature: bool) -> impl Fn(&str) -> Result<Box<dyn Read>> {
    let mut sig: Vec<_> = (0..SIGNATURE.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&SIGNATURE[i..i + 2], 16).unwrap())
        .collect();
    if bad_signature {
        sig[0] ^= 1;
    }
    let entry = |name: &str, hash: String, size: usize| json!({"size":size,"sha256":hash,"url":format!("/release/baku/files/{hash}/{name}")});
    let mut targets = json!({
        "sha256sums":entry("SHA256SUMS",format!("{:x}",Sha256::digest(SUMS)),SUMS.len()),
        "sha256sums-sig":entry("SHA256SUMS.sig",format!("{:x}",Sha256::digest(&sig)),sig.len())
    });
    let corrupt = b"not the signed archive";
    for line in SUMS.lines().take(3) {
        let (hash, name) = line.split_once("  ").unwrap();
        let platform = name
            .strip_prefix("baku-0.0.0-dev-39-")
            .unwrap()
            .split('.')
            .next()
            .unwrap();
        targets[platform] = entry(name, hash.to_string(), corrupt.len());
    }
    let manifest = json!({"schema":1,"app":"baku","artifact":"cli","channel":"dev","release":{"version":"0.0.0-dev-39","targets":targets}});
    move |url: &str| -> Result<Box<dyn Read>> {
        let bytes = if url.ends_with("dev.json") {
            serde_json::to_vec(&manifest)?
        } else if url.ends_with("SHA256SUMS") {
            SUMS.as_bytes().to_vec()
        } else if url.ends_with("SHA256SUMS.sig") {
            sig.clone()
        } else {
            corrupt.to_vec()
        };
        Ok(Box::new(Cursor::new(bytes)))
    }
}

#[test]
fn signature_and_archive_tampering_leave_the_install_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let prefix = dir.path().join("baku");
    let bin = dir.path().join("links");
    let versions = prefix.join("versions");
    let original = versions.join("0.6.1/bin");
    fs::create_dir_all(&original).unwrap();
    let cli = original.join(binary("ba"));
    fs::write(&cli, b"previous").unwrap();
    let receipt = br#"{"app":"baku","artifact":"cli","method":"direct","channel":"stable"}"#;
    fs::write(prefix.join("install.json"), receipt).unwrap();
    point(&prefix, "0.6.1", dir.path()).unwrap();
    let options = Options {
        prefix: prefix.clone(),
        bin: bin.clone(),
        channel: "dev".into(),
        check: false,
        force: true,
    };
    for (bad_sig, message) in [
        (true, "Invalid SHA256SUMS signature"),
        (false, "SHA-256 or size mismatch"),
    ] {
        let error = options.execute(&source(bad_sig)).unwrap_err();
        assert!(error.to_string().contains(message), "{error:#}");
        assert_eq!(fs::read(prefix.join("install.json")).unwrap(), receipt);
        assert_eq!(current(&prefix).unwrap().as_deref(), Some("0.6.1"));
        assert_eq!(fs::read(&cli).unwrap(), b"previous");
        assert_eq!(versions.read_dir().unwrap().count(), 1);
        assert!(!bin.exists());
    }
}

#[test]
fn check_only_reads_and_verifies_signed_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let options = Options {
        prefix: dir.path().join("prefix"),
        bin: dir.path().join("bin"),
        channel: "dev".into(),
        check: true,
        force: false,
    };
    let fetch = source(false);
    let checked = options
        .execute(&|url| {
            assert!(!url.contains("baku-0.0.0-dev-39-"));
            fetch(url)
        })
        .unwrap();
    assert_eq!(checked["latest"], "0.0.0-dev-39");
    assert_eq!(checked["signature_verified"], true);
    assert_eq!(dir.path().read_dir().unwrap().count(), 0);
}
