//! Lapis 1 penyaring ingest: cache hash paket mentah sebelum pencarian
//! kandidat dan verifikasi MAC.

use std::collections::{HashMap, VecDeque};

use sha2::{Digest, Sha256};

/// Status hasil pengecekan cache hash paket mentah pada Lapis 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawPacketCacheStatus {
    /// Paket mentah belum tercatat dalam jendela TTL aktif; telah dicatat ke cache.
    MissInserted,
    /// Hash paket mentah sudah tercatat dan belum kedaluwarsa.
    DuplicateHit,
}

#[derive(Debug, Clone, Copy)]
struct CacheEntry {
    expires_at_secs: u64,
    generation: u64,
}

#[derive(Debug, Clone, Copy)]
struct QueueItem {
    digest: [u8; 32],
    generation: u64,
}

/// Cache berbatas kapasitas dan TTL untuk digest SHA-256 paket mentah.
#[derive(Debug, Clone)]
pub struct RawPacketHashCache {
    max_entries: usize,
    ttl_secs: u64,
    next_generation: u64,
    entries: HashMap<[u8; 32], CacheEntry>,
    order: VecDeque<QueueItem>,
}

impl RawPacketHashCache {
    /// Membuat cache baru dengan batas maksimum entri dan masa berlaku (`ttl_secs`).
    #[must_use]
    pub fn new(max_entries: usize, ttl_secs: u64) -> Self {
        Self {
            max_entries: max_entries.max(1),
            ttl_secs: ttl_secs.max(1),
            next_generation: 0,
            entries: HashMap::with_capacity(max_entries.clamp(1, 4096)),
            order: VecDeque::with_capacity(max_entries.clamp(1, 4096)),
        }
    }

    /// Menghitung digest SHA-256 dari byte paket mentah.
    #[must_use]
    pub fn digest_raw(raw_packet: &[u8]) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(raw_packet);
        hasher.finalize().into()
    }

    /// Memeriksa apakah `raw_packet` sudah ada di cache pada `now_secs`.
    /// Jika belum ada atau sudah kedaluwarsa, entri baru disimpan.
    pub fn check_and_insert(&mut self, raw_packet: &[u8], now_secs: u64) -> RawPacketCacheStatus {
        self.evict_expired(now_secs);

        let digest = Self::digest_raw(raw_packet);
        if let Some(existing) = self.entries.get(&digest)
            && now_secs < existing.expires_at_secs
        {
            return RawPacketCacheStatus::DuplicateHit;
        }

        self.evict_if_full();

        self.next_generation = self.next_generation.wrapping_add(1);
        let generation = self.next_generation;
        let expires_at_secs = now_secs.saturating_add(self.ttl_secs);

        self.entries.insert(
            digest,
            CacheEntry {
                expires_at_secs,
                generation,
            },
        );
        self.order.push_back(QueueItem { digest, generation });

        RawPacketCacheStatus::MissInserted
    }

    /// Jumlah entri aktif (belum kedaluwarsa) pada `now_secs`.
    #[must_use]
    pub fn active_len(&mut self, now_secs: u64) -> usize {
        self.evict_expired(now_secs);
        self.entries.len()
    }

    fn evict_expired(&mut self, now_secs: u64) {
        self.entries
            .retain(|_, entry| now_secs < entry.expires_at_secs);
        while let Some(front) = self.order.front() {
            match self.entries.get(&front.digest) {
                Some(entry) if entry.generation == front.generation => break,
                _ => {
                    self.order.pop_front();
                }
            }
        }
    }

    fn evict_if_full(&mut self) {
        while self.entries.len() >= self.max_entries {
            match self.order.pop_front() {
                Some(front) => {
                    if let Some(entry) = self.entries.get(&front.digest)
                        && entry.generation == front.generation
                    {
                        self.entries.remove(&front.digest);
                    }
                }
                None => {
                    self.entries.clear();
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_duplicate_within_ttl_and_allows_after_expiry() {
        let mut cache = RawPacketHashCache::new(16, 60);
        let pkt = b"raw-observation-packet-v1";

        assert_eq!(
            cache.check_and_insert(pkt, 1_000),
            RawPacketCacheStatus::MissInserted
        );
        assert_eq!(
            cache.check_and_insert(pkt, 1_030),
            RawPacketCacheStatus::DuplicateHit
        );
        // Tepat pada batas expires_at_secs (1_060) dianggap kedaluwarsa.
        assert_eq!(
            cache.check_and_insert(pkt, 1_060),
            RawPacketCacheStatus::MissInserted
        );
    }

    #[test]
    fn enforces_max_capacity_without_unbounded_growth() {
        let mut cache = RawPacketHashCache::new(2, 120);

        assert_eq!(
            cache.check_and_insert(b"pkt-1", 100),
            RawPacketCacheStatus::MissInserted
        );
        assert_eq!(
            cache.check_and_insert(b"pkt-2", 101),
            RawPacketCacheStatus::MissInserted
        );
        assert_eq!(
            cache.check_and_insert(b"pkt-3", 102),
            RawPacketCacheStatus::MissInserted
        );

        assert_eq!(cache.active_len(102), 2);
    }
}
