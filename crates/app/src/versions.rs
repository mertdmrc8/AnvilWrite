//! Belge bazlı canlı Sürüm Geçmişi / Anlık Görüntü (Snapshot) deposu.
//!
//! Anlık görüntüler `%LOCALAPPDATA%\AnvilWrite\versions\<doc_key>\` klasöründe kompakt JSON olarak saklanır
//! (belge başına en fazla 25 anlık görüntü tutulur).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anvilwrite_core::Document;
use serde::{Deserialize, Serialize};

use crate::app::current_date_tr;

/// Belge başına saklanan maksimum sürüm anlık görüntüsü sayısı.
pub const MAX_VERSION_SNAPSHOTS: usize = 25;

static SNAPSHOT_SEQ: AtomicU64 = AtomicU64::new(1);

/// Kaydedilmiş belge sürüm anlık görüntüsü.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VersionSnapshot {
    pub id: String,
    pub label: String,
    pub timestamp_str: String,
    pub word_count: usize,
    pub block_count: usize,
    pub doc: Document,
}

/// Dosya yolu veya belge başlığından dosya sistemi için güvenli ve çakışmasız klasör anahtarı üretir.
pub fn document_version_key(file_path: Option<&Path>, doc_title: &str) -> String {
    let raw_key = file_path
        .map(|p| p.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| format!("untitled:{}", doc_title.trim().to_lowercase()));
    let stem = file_path
        .and_then(|p| p.file_stem())
        .and_then(|s| s.to_str())
        .unwrap_or(doc_title.trim());

    let mut clean: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .take(28)
        .collect();
    clean = clean.trim_matches('_').to_string();
    if clean.is_empty() {
        clean = "belge".to_string();
    }

    // 64-bit FNV-1a özeti (farklı klasörlerdeki aynı adlı belgeler çakışmasın)
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in raw_key.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{}_{:016x}", clean, hash)
}

/// `%LOCALAPPDATA%\AnvilWrite\versions\<doc_key>\` dizin yolunu döndürür.
pub fn versions_dir_for_document(file_path: Option<&Path>, doc_title: &str) -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("AnvilWrite")
        .join("versions")
        .join(document_version_key(file_path, doc_title))
}

/// Belirli bir klasöre kompakt JSON belge anlık görüntüsü kaydeder ve en fazla 25 güncel sürümü korur.
pub fn save_version_snapshot_to_dir(
    dir: &Path,
    doc: &Document,
    label: &str,
) -> Result<VersionSnapshot, String> {
    fs::create_dir_all(dir).map_err(|e| format!("Sürüm klasörü oluşturulamadı: {}", e))?;

    let epoch_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let seq = SNAPSHOT_SEQ.fetch_add(1, Ordering::Relaxed);
    let id = format!("{:016}_{:06}", epoch_ms, seq);
    let timestamp_str = current_date_tr();
    let trimmed = label.trim();
    let final_label = if trimmed.is_empty() {
        format!("Anlık Görüntü {}", timestamp_str)
    } else {
        trimmed.to_string()
    };

    let stats = doc.compute_stats();
    let snap = VersionSnapshot {
        id: id.clone(),
        label: final_label,
        timestamp_str,
        word_count: stats.words,
        block_count: doc.blocks.len(),
        doc: doc.clone(),
    };

    let json = serde_json::to_string(&snap)
        .map_err(|e| format!("Anlık görüntü serileştirilemedi: {}", e))?;
    let file_path = dir.join(format!("{}.json", id));
    anvilwrite_io::atomic_fs::write_atomic(&file_path, json.as_bytes())
        .map_err(|e| format!("Anlık görüntü yazılamadı: {}", e))?;

    prune_old_snapshots(dir, MAX_VERSION_SNAPSHOTS);
    Ok(snap)
}

fn prune_old_snapshots(dir: &Path, max_keep: usize) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
        .collect();
    if files.len() <= max_keep {
        return;
    }
    // En yeni dosya adları sonda yer alır (monoton artan epoch_ms + seq); en eskileri baştan sil!
    files.sort();
    let remove_count = files.len().saturating_sub(max_keep);
    for old_path in files.into_iter().take(remove_count) {
        let _ = fs::remove_file(old_path);
    }
}

/// Klasördeki tüm geçerli sürüm anlık görüntülerini en yeniden en eskiye sıralı döndürür.
pub fn list_version_snapshots_in_dir(dir: &Path) -> Vec<(PathBuf, VersionSnapshot)> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<(PathBuf, VersionSnapshot)> = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        if let Ok(snap) = load_version_snapshot_from_path(&path) {
            out.push((path, snap));
        }
    }
    out.sort_by(|a, b| b.1.id.cmp(&a.1.id));
    out
}

/// Diskteki tek bir JSON anlık görüntü dosyasını yükler.
pub fn load_version_snapshot_from_path(path: &Path) -> Result<VersionSnapshot, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("Sürüm okunamadı: {}", e))?;
    serde_json::from_str::<VersionSnapshot>(&raw)
        .map_err(|e| format!("Sürüm dosyası geçersiz: {}", e))
}

/// Diskteki tek bir sürüm anlık görüntü dosyasını siler.
pub fn delete_version_snapshot(path: &Path) -> Result<(), String> {
    fs::remove_file(path).map_err(|e| format!("Sürüm silinemedi: {}", e))
}
