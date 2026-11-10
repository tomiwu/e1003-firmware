//! Data cache (issue 021): one NVS blob in the `storage` partition. Core `fetch` gives the
//! format; this module only reads and writes the bytes. No cache is not an error.

use e1003_core::fetch::MAX_BODY;
use esp_idf_svc::nvs::{EspCustomNvsPartition, EspNvs, NvsCustom};
use esp_idf_svc::sys::EspError;

use crate::wifi_config::{CACHE_KEY, CACHE_NAMESPACE, CACHE_PARTITION};

/// Header line plus the largest body.
const MAX_ENTRY: usize = MAX_BODY + 64;

/// The cache store.
pub struct Cache {
    nvs: EspNvs<NvsCustom>,
}

impl Cache {
    /// Opens the cache partition.
    ///
    /// # Errors
    /// No `storage` partition of type NVS, or NVS init error.
    pub fn open() -> Result<Self, EspError> {
        let part = EspCustomNvsPartition::take(CACHE_PARTITION)?;
        Ok(Self {
            nvs: EspNvs::new(part, CACHE_NAMESPACE, true)?,
        })
    }

    /// The cache bytes, or `None` when there is no entry.
    ///
    /// # Errors
    /// NVS read error.
    pub fn load(&self) -> Result<Option<Vec<u8>>, EspError> {
        let mut buf = vec![0u8; MAX_ENTRY];
        Ok(self.nvs.get_blob(CACHE_KEY, &mut buf)?.map(<[u8]>::to_vec))
    }

    /// Replaces the cache bytes.
    ///
    /// # Errors
    /// NVS write error (for example a full partition).
    pub fn save(&self, bytes: &[u8]) -> Result<(), EspError> {
        self.nvs.set_blob(CACHE_KEY, bytes)
    }
}
