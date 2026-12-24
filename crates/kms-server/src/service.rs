use std::net::IpAddr;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kms_core::{KmsConfig, KmsRequest, KmsVersion, ProductDatabase, build_response, parse_request};
use kms_store::{Activation, Client, Store};

use crate::error::Result;
use crate::identity::Identity;

/// How the emulated host presents itself and what it remembers.
#[derive(Clone, Debug)]
pub struct HostOptions {
    /// Generated per product when absent.
    pub epid: Option<String>,
    pub lcid: u16,
    /// Generated when absent.
    pub hwid: Option<[u8; 8]>,
    pub client_count: Option<u32>,
    pub activation_interval_minutes: u32,
    pub renewal_interval_minutes: u32,
    /// How long the ledger keeps clients that stop calling.
    pub client_lifetime: Duration,
}

/// An encoded reply and the protocol version it answers.
pub(crate) struct Answer {
    pub(crate) bytes: Vec<u8>,
    pub(crate) version: KmsVersion,
}

/// Turns KMS request payloads into responses and records the clients it serves.
pub struct KmsService {
    config: KmsConfig,
    identity: Identity,
    products: ProductDatabase,
    store: Option<Mutex<Store>>,
    client_lifetime: Duration,
}

impl KmsService {
    /// Prepares the host identity, reusing the one saved in `store` if any.
    ///
    /// # Errors
    ///
    /// Fails when the identity cannot be read, generated or saved.
    pub fn new(
        options: &HostOptions,
        products: ProductDatabase,
        store: Option<Store>,
    ) -> Result<Self> {
        let identity = Identity::load(options, &products, store.as_ref())?;
        log::info!("hardware ID {:016X}", u64::from_be_bytes(identity.hwid));

        let config = KmsConfig {
            hwid: identity.hwid,
            client_count: options.client_count,
            activation_interval_minutes: options.activation_interval_minutes,
            renewal_interval_minutes: options.renewal_interval_minutes,
        };

        Ok(Self {
            config,
            identity,
            products,
            store: store.map(Mutex::new),
            client_lifetime: options.client_lifetime,
        })
    }

    pub fn products(&self) -> &ProductDatabase {
        &self.products
    }

    /// Lists recorded clients, most recent first, or none without a database.
    ///
    /// Blocks on the database, so async callers must use a blocking thread.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn clients(&self) -> Result<Vec<Client>> {
        let Some(store) = &self.store else {
            return Ok(Vec::new());
        };

        let store = store.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(store.clients()?)
    }

    /// Blocks on the database, so async callers must use a blocking thread.
    pub(crate) fn answer(&self, payload: &[u8], address: IpAddr) -> Result<Answer> {
        let call = parse_request(payload)?;
        let epid = self.identity.epid(call.request().kms_counted_id);
        let built = build_response(&call, &self.config, epid.to_owned())?;

        let request = call.request();
        let activation = self.describe(request, built.response.epid, address);
        log::info!(
            "KMS v{} request from {address}: {:?} wants {} ({})",
            request.version.major(),
            activation.machine_name,
            activation.sku,
            activation.license_status,
        );
        self.record(&activation);

        Ok(Answer {
            bytes: built.bytes,
            version: request.version,
        })
    }

    fn describe(&self, request: &KmsRequest, epid: String, address: IpAddr) -> Activation {
        let application = self.products.application_name(request.application_id);
        let sku = self.products.sku_name(request.sku_id);

        Activation {
            client_machine_id: request.client_machine_id,
            machine_name: request.machine_name.clone(),
            application: application
                .map_or_else(|| request.application_id.to_string(), ToOwned::to_owned),
            sku: sku.map_or_else(|| request.sku_id.to_string(), ToOwned::to_owned),
            license_status: license_status(request.license_status).to_owned(),
            epid,
            address,
            unix_seconds: unix_seconds(),
        }
    }

    /// The ledger is diagnostic, so a failed write must not cost a client its answer.
    fn record(&self, activation: &Activation) {
        let Some(store) = &self.store else {
            return;
        };

        let mut store = store.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(error) = store.record(activation, self.client_lifetime) {
            log::error!(
                "cannot record client {}: {error}",
                activation.client_machine_id
            );
        }
    }
}

fn license_status(code: u32) -> &'static str {
    match code {
        0 => "Unlicensed",
        1 => "Activated",
        2 => "Grace Period",
        3 => "Out-of-Tolerance Grace Period",
        4 => "Non-Genuine Grace Period",
        5 => "Notifications Mode",
        6 => "Extended Grace Period",
        _ => "Unknown",
    }
}

fn unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok())
        .unwrap_or_default()
}
