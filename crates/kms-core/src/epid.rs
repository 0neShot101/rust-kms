//! Generation of the extended product ID (ePID) that names a KMS host.

use rand::Rng;
use rand::seq::SliceRandom;
use uuid::Uuid;

use crate::calendar::{civil_from_days, days_from_civil, utc_days_now};
use crate::error::{Error, Result};
use crate::product::{Host, HostKey, ProductDatabase};

/// Windows Server 2019, for products that no listed key activates.
static FALLBACK_KEY: HostKey = HostKey {
    group: 206,
    first_id: 551_000_000,
    last_id: 570_999_999,
    excluded_hosts: Vec::new(),
    activates: Vec::new(),
};
const FALLBACK_BUILD: u32 = 17763;

impl ProductDatabase {
    /// Generates a plausible ePID for a host that activates `counted_id`.
    ///
    /// # Errors
    ///
    /// Fails when the database lists no host able to use the product's key.
    pub fn generate_epid(&self, counted_id: Uuid, lcid: u16) -> Result<String> {
        let today = utc_days_now()?;
        let listed = self
            .keys
            .iter()
            .find(|key| key.activates.contains(&counted_id));
        let key = listed.unwrap_or(&FALLBACK_KEY);

        let hosts: Vec<&Host> = self
            .hosts
            .iter()
            .enumerate()
            .filter(|(index, host)| match listed {
                Some(key) => !key.excluded_hosts.contains(index),
                None => host.build == FALLBACK_BUILD,
            })
            .map(|(_, host)| host)
            .collect();

        let mut random = rand::thread_rng();
        let host = hosts
            .choose(&mut random)
            .ok_or_else(|| Error::ProductDatabase("no host can use this key".to_owned()))?;
        let key_id = random.gen_range(key.first_id..=key.last_id);
        let day = random.gen_range(host.release_day..=today.max(host.release_day));

        let (year, _, _) = civil_from_days(day);
        let day_of_year = day - days_from_civil(year, 1, 1);

        Ok(format!(
            "{:05}-{:05}-{:03}-{:06}-03-{lcid}-{:04}.0000-{day_of_year:03}{year:04}",
            host.platform,
            key.group,
            key_id / 1_000_000,
            key_id % 1_000_000,
            host.build,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widths(epid: &str) -> Vec<usize> {
        epid.split('-').map(str::len).collect()
    }

    #[test]
    fn every_product_gets_a_well_formed_epid() {
        let database = ProductDatabase::bundled().unwrap();

        for sku in database.skus() {
            let epid = database.generate_epid(sku.counted_id, 1033).unwrap();
            let widths = widths(&epid);

            assert_eq!(widths[..6], [5, 5, 3, 6, 2, 4], "{epid}");
            assert_eq!(widths[7], 7, "{epid}");
        }
    }

    #[test]
    fn unknown_products_fall_back_to_server_2019() {
        let database = ProductDatabase::bundled().unwrap();
        let epid = database.generate_epid(Uuid::nil(), 1033).unwrap();

        assert!(epid.contains("-00206-"), "{epid}");
        assert!(epid.contains("-17763.0000-"), "{epid}");
    }
}
