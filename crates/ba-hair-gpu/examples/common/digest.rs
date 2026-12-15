use anyhow::Result;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{BufReader, Read},
    path::Path,
};
pub fn digest(path: &Path) -> Result<serde_json::Value> {
    let mut stream = BufReader::new(File::open(path)?);
    let mut h = Sha256::new();
    let mut crc = !0u32;
    let mut table = [0u32; 256];
    for (i, x) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = (c >> 1) ^ if c & 1 == 1 { 0xedb88320 } else { 0 };
        }
        *x = c;
    }
    let mut buf = [0u8; 32768];
    loop {
        let n = stream.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        for &b in &buf[..n] {
            crc = (crc >> 8) ^ table[((crc ^ b as u32) & 255) as usize]
        }
    }
    Ok(
        json!({"sha256":format!("{:x}",h.finalize()),"crc32":!crc,"bytes":fs::metadata(path)?.len()}),
    )
}
