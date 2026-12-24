//! The host identity that clients see, kept across restarts when there is a database.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use kms_core::{ProductDatabase, Uuid};
use kms_store::Store;

use crate::error::{Error, Result};
use crate::service::HostOptions;

const HWID_KEY: &str = "hwid";

pub(crate) struct Identity {
    pub(crate) hwid: [u8; 8],
    epids: Epids,
}

enum Epids {
    Fixed(String),
    /// Covers known products only, so clients cannot make it grow.
    PerProduct {
        known: HashMap<Uuid, String>,
        unknown: String,
    },
}

impl Identity {
    /// Uses what `options` fixes, then what `store` remembers, and generates the rest.
    pub(crate) fn load(
        options: &HostOptions,
        products: &ProductDatabase,
        store: Option<&Store>,
    ) -> Result<Self> {
        let hwid = match options.hwid {
            Some(hwid) => hwid,
            None => load_hwid(store)?,
        };

        if let Some(epid) = &options.epid {
            let epids = Epids::Fixed(epid.clone());
            return Ok(Self { hwid, epids });
        }

        let load_epid = |product: Uuid| {
            let key = format!("epid/{}/{product}", options.lcid);
            remember(store, &key, || {
                Ok(products.generate_epid(product, options.lcid)?)
            })
        };

        let mut known = HashMap::new();
        for sku in products.skus() {
            if let Entry::Vacant(entry) = known.entry(sku.counted_id) {
                entry.insert(load_epid(sku.counted_id)?);
            }
        }

        let epids = Epids::PerProduct {
            known,
            unknown: load_epid(Uuid::nil())?,
        };
        Ok(Self { hwid, epids })
    }

    pub(crate) fn epid(&self, product: Uuid) -> &str {
        match &self.epids {
            Epids::Fixed(epid) => epid,
            Epids::PerProduct { known, unknown } => known.get(&product).unwrap_or(unknown),
        }
    }
}

/// Parses 16 hex digits, with or without a `0x` prefix.
pub(crate) fn parse_hwid(text: &str) -> Option<[u8; 8]> {
    let digits = text.strip_prefix("0x").unwrap_or(text);
    let is_valid = digits.len() == 16 && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
    if !is_valid {
        return None;
    }

    u64::from_str_radix(digits, 16).ok().map(u64::to_be_bytes)
}

fn load_hwid(store: Option<&Store>) -> Result<[u8; 8]> {
    let text = remember(store, HWID_KEY, || {
        Ok(format!("{:016X}", rand::random::<u64>()))
    })?;

    parse_hwid(&text).ok_or(Error::StoredHwid(text))
}

fn remember(
    store: Option<&Store>,
    key: &str,
    generate: impl FnOnce() -> Result<String>,
) -> Result<String> {
    let Some(store) = store else {
        return generate();
    };

    if let Some(value) = store.setting(key)? {
        return Ok(value);
    }

    let value = generate()?;
    store.save_setting(key, &value)?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> HostOptions {
        HostOptions {
            epid: None,
            lcid: 1033,
            hwid: None,
            client_count: None,
            activation_interval_minutes: 120,
            renewal_interval_minutes: 10_080,
            client_lifetime: std::time::Duration::from_secs(60),
        }
    }

    #[test]
    fn a_database_keeps_the_whole_identity() {
        let products = ProductDatabase::bundled().unwrap();
        let store = Store::in_memory().unwrap();

        let first = Identity::load(&options(), &products, Some(&store)).unwrap();
        let second = Identity::load(&options(), &products, Some(&store)).unwrap();

        assert_eq!(first.hwid, second.hwid);
        for sku in products.skus() {
            assert_eq!(first.epid(sku.counted_id), second.epid(sku.counted_id));
        }
    }

    #[test]
    fn invented_products_share_one_epid() {
        let products = ProductDatabase::bundled().unwrap();
        let identity = Identity::load(&options(), &products, None).unwrap();

        let first = identity.epid(Uuid::from_u128(1));
        assert_eq!(first, identity.epid(Uuid::from_u128(2)));
    }

    #[test]
    fn fixed_values_win_over_stored_ones() {
        let products = ProductDatabase::bundled().unwrap();
        let store = Store::in_memory().unwrap();
        Identity::load(&options(), &products, Some(&store)).unwrap();

        let fixed = HostOptions {
            epid: Some("fixed".to_owned()),
            hwid: Some([1; 8]),
            ..options()
        };
        let identity = Identity::load(&fixed, &products, Some(&store)).unwrap();

        assert_eq!(identity.epid(Uuid::nil()), "fixed");
        assert_eq!(identity.hwid, [1; 8]);
    }

    #[test]
    fn a_damaged_hwid_is_reported() {
        let products = ProductDatabase::bundled().unwrap();
        let store = Store::in_memory().unwrap();
        store.save_setting(HWID_KEY, "not hex").unwrap();

        let result = Identity::load(&options(), &products, Some(&store));
        assert!(matches!(result, Err(Error::StoredHwid(_))));
    }

    #[test]
    fn hwid_accepts_only_eight_bytes() {
        let expected = Some([0x36, 0x4f, 0x46, 0x3a, 0x88, 0x63, 0xd3, 0x5f]);

        assert_eq!(parse_hwid("364F463A8863D35F"), expected);
        assert_eq!(parse_hwid("0x364F463A8863D35F"), expected);
        assert_eq!(parse_hwid("364F"), None);
        assert_eq!(parse_hwid("+64F463A8863D35F"), None);
    }
}
