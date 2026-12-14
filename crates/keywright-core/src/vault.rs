//! Encrypted files for clipboard history, macros and the shelf (D-010):
//! XChaCha20-Poly1305 with a random 256-bit key. The key itself is wrapped
//! by Windows DPAPI in the app, so it only opens for the same Windows user.

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};

const MAGIC: &[u8; 4] = b"TRV1";

pub struct Vault {
    cipher: XChaCha20Poly1305,
}

#[derive(Debug, PartialEq, Eq)]
pub enum VaultError {
    NotAVaultFile,
    /// Wrong key or tampered data.
    Corrupt,
    Random,
}

impl std::fmt::Display for VaultError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            VaultError::NotAVaultFile => "not a Keywright vault file",
            VaultError::Corrupt => "cannot decrypt (wrong user or damaged file)",
            VaultError::Random => "no system randomness",
        })
    }
}

pub fn random_key() -> Result<[u8; 32], VaultError> {
    let mut k = [0u8; 32];
    getrandom::fill(&mut k).map_err(|_| VaultError::Random)?;
    Ok(k)
}

impl Vault {
    pub fn new(key: &[u8; 32]) -> Vault {
        Vault {
            cipher: XChaCha20Poly1305::new(key.into()),
        }
    }

    pub fn seal(&self, plaintext: &[u8]) -> Result<Vec<u8>, VaultError> {
        let mut nonce = [0u8; 24];
        getrandom::fill(&mut nonce).map_err(|_| VaultError::Random)?;
        let ct = self
            .cipher
            .encrypt(XNonce::from_slice(&nonce), plaintext)
            .map_err(|_| VaultError::Corrupt)?;
        let mut out = Vec::with_capacity(4 + 24 + ct.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ct);
        Ok(out)
    }

    pub fn open(&self, data: &[u8]) -> Result<Vec<u8>, VaultError> {
        if data.len() < 4 + 24 + 16 || &data[..4] != MAGIC {
            return Err(VaultError::NotAVaultFile);
        }
        self.cipher
            .decrypt(XNonce::from_slice(&data[4..28]), &data[28..])
            .map_err(|_| VaultError::Corrupt)
    }

    /// Writes atomically: temp file, then rename over the old one.
    pub fn save(&self, path: &std::path::Path, plaintext: &[u8]) -> std::io::Result<()> {
        let sealed = self
            .seal(plaintext)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, sealed)?;
        std::fs::rename(&tmp, path)
    }

    /// Reads a vault file; a missing file is `Ok(None)`.
    pub fn load(&self, path: &std::path::Path) -> Result<Option<Vec<u8>>, String> {
        match std::fs::read(path) {
            Ok(data) => self
                .open(&data)
                .map(Some)
                .map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_tamper_detection() {
        let v = Vault::new(&random_key().unwrap());
        let sealed = v.seal(b"secret clipboard").unwrap();
        assert!(!sealed.windows(6).any(|w| w == b"secret"));
        assert_eq!(v.open(&sealed).unwrap(), b"secret clipboard");
        let mut bad = sealed.clone();
        let last = bad.len() - 1;
        bad[last] ^= 1;
        assert_eq!(v.open(&bad), Err(VaultError::Corrupt));
        let other = Vault::new(&random_key().unwrap());
        assert_eq!(other.open(&sealed), Err(VaultError::Corrupt));
        assert_eq!(v.open(b"hello"), Err(VaultError::NotAVaultFile));
    }

    #[test]
    fn same_plaintext_gives_different_ciphertext() {
        let v = Vault::new(&[7; 32]);
        assert_ne!(v.seal(b"x").unwrap(), v.seal(b"x").unwrap());
    }

    #[test]
    fn save_and_load_files() {
        let dir = std::env::temp_dir().join(format!("keywright-vault-{}", std::process::id()));
        let path = dir.join("h.vault");
        let v = Vault::new(&[1; 32]);
        assert_eq!(v.load(&path).unwrap(), None);
        v.save(&path, b"data").unwrap();
        assert_eq!(v.load(&path).unwrap().unwrap(), b"data");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
