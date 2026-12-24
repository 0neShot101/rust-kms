//! Product names and ePID parameters from the bundled database.

use std::collections::HashMap;
use std::str::FromStr;

use roxmltree::{Document, Node};
use uuid::Uuid;

use crate::calendar::parse_date_day;
use crate::error::{Error, Result};

const BUNDLED_XML: &str = include_str!("../../../data/KmsDataBase.xml");

/// A Windows build that a genuine KMS host could be running.
#[derive(Clone, Debug)]
pub(crate) struct Host {
    pub(crate) build: u32,
    pub(crate) platform: u32,
    pub(crate) release_day: i64,
}

/// A KMS host key: the ID range it covers and the products it activates.
#[derive(Clone, Debug)]
pub(crate) struct HostKey {
    pub(crate) group: u32,
    pub(crate) first_id: u32,
    pub(crate) last_id: u32,
    /// Indexes into the hosts too old for this key.
    pub(crate) excluded_hosts: Vec<usize>,
    pub(crate) activates: Vec<Uuid>,
}

/// A product edition, with what a client must send to activate it.
#[derive(Clone, Debug)]
pub struct Sku {
    pub id: Uuid,
    pub name: String,
    /// The products it is counted with, such as `Windows Server 2022`.
    pub group: String,
    /// The KMS client setup key Microsoft publishes for this edition.
    pub setup_key: Option<String>,
    pub application_id: Uuid,
    pub counted_id: Uuid,
    pub protocol: u16,
    pub required_clients: u32,
}

#[derive(Clone, Debug)]
pub struct ProductDatabase {
    pub(crate) hosts: Vec<Host>,
    pub(crate) keys: Vec<HostKey>,
    applications: HashMap<Uuid, String>,
    skus: Vec<Sku>,
}

impl ProductDatabase {
    /// Loads the database compiled into this crate.
    ///
    /// # Errors
    ///
    /// Fails when the bundled XML is malformed.
    pub fn bundled() -> Result<Self> {
        let document = Document::parse(BUNDLED_XML)
            .map_err(|error| Error::ProductDatabase(error.to_string()))?;
        let elements = |tag| {
            document
                .descendants()
                .filter(move |node| node.has_tag_name(tag))
        };

        Ok(Self {
            hosts: elements("WinBuild")
                .filter(|node| node.attribute("UseForEpid") == Some("true"))
                .map(parse_host)
                .collect::<Result<_>>()?,
            keys: elements("CsvlkItem")
                .filter(|node| has_id_range(*node))
                .map(parse_key)
                .collect::<Result<_>>()?,
            applications: elements("AppItem")
                .map(|node| Ok((parse(node, "Id")?, text(node, "DisplayName")?.to_owned())))
                .collect::<Result<_>>()?,
            skus: elements("SkuItem").map(parse_sku).collect::<Result<_>>()?,
        })
    }

    pub fn skus(&self) -> &[Sku] {
        &self.skus
    }

    pub fn application_name(&self, id: Uuid) -> Option<&str> {
        self.applications.get(&id).map(String::as_str)
    }

    pub fn sku_name(&self, id: Uuid) -> Option<&str> {
        self.skus
            .iter()
            .find(|sku| sku.id == id)
            .map(|sku| sku.name.as_str())
    }
}

fn parse_host(node: Node<'_, '_>) -> Result<Host> {
    Ok(Host {
        build: parse(node, "BuildNumber")?,
        platform: parse(node, "PlatformId")?,
        release_day: parse_date_day(text(node, "ReleaseDate")?)?,
    })
}

/// Some keys are listed without the range that an ePID needs.
fn has_id_range(node: Node<'_, '_>) -> bool {
    ["GroupId", "MinKeyId", "MaxKeyId"]
        .iter()
        .all(|name| node.attribute(*name).is_some_and(|value| !value.is_empty()))
}

fn parse_key(node: Node<'_, '_>) -> Result<HostKey> {
    let key = HostKey {
        group: parse(node, "GroupId")?,
        first_id: parse(node, "MinKeyId")?,
        last_id: parse(node, "MaxKeyId")?,
        excluded_hosts: parse_indexes(node.attribute("InvalidWinBuild").unwrap_or_default())?,
        activates: node
            .children()
            .filter(|child| child.has_tag_name("Activate"))
            .map(|child| parse(child, "KmsItem"))
            .collect::<Result<_>>()?,
    };

    if key.first_id > key.last_id {
        return Err(Error::ProductDatabase(format!(
            "group {} has an inverted key range",
            key.group
        )));
    }

    Ok(key)
}

fn parse_sku(node: Node<'_, '_>) -> Result<Sku> {
    let orphan = || Error::ProductDatabase("SkuItem outside of a KmsItem".to_owned());
    let item = node.parent_element().ok_or_else(orphan)?;
    let application = item.parent_element().ok_or_else(orphan)?;

    // The database spells this attribute two ways.
    let protocol = item
        .attribute("DefaultKmsProtocol")
        .or_else(|| item.attribute("DefaultKmsprotocol"))
        .unwrap_or("6.0");
    let required_clients = item.attribute("NCountPolicy").unwrap_or("25");
    let is_published = node.attribute("IsGeneratedGvlk") != Some("true");
    let setup_key = node
        .attribute("Gvlk")
        .filter(|key| is_published && !key.is_empty());

    Ok(Sku {
        id: parse(node, "Id")?,
        name: text(node, "DisplayName")?.to_owned(),
        group: text(item, "DisplayName")?.to_owned(),
        setup_key: setup_key.map(ToOwned::to_owned),
        application_id: parse(application, "Id")?,
        counted_id: parse(item, "Id")?,
        protocol: convert("DefaultKmsProtocol", protocol.trim_end_matches(".0"))?,
        required_clients: convert("NCountPolicy", required_clients)?,
    })
}

/// Parses a list such as `[0,1,2]`.
fn parse_indexes(list: &str) -> Result<Vec<usize>> {
    list.trim_matches(['[', ']'])
        .split(',')
        .filter(|item| !item.is_empty())
        .map(|item| convert("InvalidWinBuild", item.trim()))
        .collect()
}

fn text<'a>(node: Node<'a, '_>, name: &str) -> Result<&'a str> {
    node.attribute(name)
        .ok_or_else(|| Error::ProductDatabase(format!("{} has no {name}", node.tag_name().name())))
}

fn parse<T: FromStr>(node: Node<'_, '_>, name: &str) -> Result<T> {
    convert(name, text(node, name)?)
}

fn convert<T: FromStr>(name: &str, value: &str) -> Result<T> {
    value
        .parse()
        .map_err(|_| Error::ProductDatabase(format!("invalid {name}: {value:?}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_database_is_complete() {
        let database = ProductDatabase::bundled().unwrap();

        assert_eq!(database.applications.len(), 3);
        assert_eq!(database.hosts.len(), 8);
        assert!(database.skus.len() >= 200);
        assert!(database.keys.iter().all(|key| !key.activates.is_empty()));
    }

    #[test]
    fn every_sku_names_a_known_application() {
        let database = ProductDatabase::bundled().unwrap();

        for sku in database.skus() {
            assert!(database.application_name(sku.application_id).is_some());
            assert!(matches!(sku.protocol, 4..=6), "{}", sku.name);
        }
    }
}
