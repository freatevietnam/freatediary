use crate::crypto;
use crate::errors::AppResult;
use std::path::{Path, PathBuf};

const RAW_DIR: &str = "raw";
const MNT_DIR: &str = "mnt";

pub fn mount(encryption_key: &[u8]) -> AppResult<()> {
    let mnt = Path::new(MNT_DIR);
    if mnt.exists() {
        std::fs::remove_dir_all(mnt)?;
    }
    std::fs::create_dir_all(mnt)?;
    std::fs::create_dir_all(RAW_DIR)?;

    let raw = Path::new(RAW_DIR);
    let mut count = 0;
    if raw.exists() {
        for entry in std::fs::read_dir(raw)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() {
                let encrypted = std::fs::read(&path)?;
                match crypto::decrypt_file(&encrypted, encryption_key) {
                    Ok(decrypted) => {
                        let name = path.file_name().unwrap().to_string_lossy();
                        let decrypted_path = mnt.join(name.as_ref());
                        std::fs::write(&decrypted_path, &decrypted)?;
                        count += 1;
                    }
                    Err(e) => {
                        log::warn!("Skipping file {}: {}", path.display(), e);
                    }
                }
            }
        }
    }
    log::info!("Vault mounted: {} files decrypted", count);
    Ok(())
}

pub fn unmount(encryption_key: &[u8]) -> AppResult<()> {
    let mnt = Path::new(MNT_DIR);
    if !mnt.exists() {
        return Ok(());
    }

    let mut count = 0;
    for entry in std::fs::read_dir(mnt)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() {
            let file_data = std::fs::read(&path)?;
            let encrypted = crypto::encrypt_file(&file_data, encryption_key)?;
            let encrypted_path = Path::new(RAW_DIR).join(path.file_name().unwrap());
            std::fs::write(&encrypted_path, &encrypted)?;
            count += 1;
        }
    }
    std::fs::remove_dir_all(mnt)?;
    log::info!("Vault unmounted: {} files re-encrypted", count);
    Ok(())
}

#[allow(dead_code)]
pub fn is_mounted() -> bool {
    Path::new(MNT_DIR).exists()
}

#[allow(dead_code)]
pub fn raw_path() -> PathBuf {
    PathBuf::from(RAW_DIR)
}

#[allow(dead_code)]
pub fn mnt_path() -> PathBuf {
    PathBuf::from(MNT_DIR)
}

pub fn file_in_mnt(filename: &str) -> PathBuf {
    Path::new(MNT_DIR).join(filename)
}

pub fn file_in_raw(filename: &str) -> PathBuf {
    Path::new(RAW_DIR).join(filename)
}
