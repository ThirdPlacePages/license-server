//! Licences, their sealed material, and Issue.
//!
//! A licence is one `licenses` row and one `license_material` row per
//! profile, the default profile at position 0. The material of each profile
//! (the encrypted Content Key, the key check and the encrypted user fields) is
//! sealed under the current key-encryption key with the licence id, the
//! position and the profile URI as associated data, in the format of record
//! 0022; no User Key is stored (record 0012).
//! A record read back renders the same licence bytes (licensing record 0020).
//!
//! Issue locks the publication row, answers a repeated `reference` before it
//! refuses a withdrawn publication, checks the request's publication link
//! against the row, and calls [`lcp_license::issue::issue`] (records 0015 and
//! 0022).

use std::fmt;

use lcp_crypto::profile::Profiles;
use lcp_crypto::seal::{KeyId, SealedValue};
use lcp_crypto::secret::UserKey;
use lcp_license::issue::{IssueRequest, IssueSettings, issue};
use lcp_license::lifecycle::repeated_issue;
use lcp_license::record::{
    FieldState, LicenseId, LicenseKind, LicenseRecord, LoanTerms, ProfileMaterial, PublicationLink,
    Rights, StoredStatus, UserRecord,
};
use lcp_protocol::timestamp::Timestamp;
use zeroize::Zeroizing;

use crate::engine::{
    SHORT_TEXT, Tx, by_engine, check_text, on_pool, on_tx, time_from_i64, time_to_i64, to_i64,
    to_u64,
};
use crate::error::StoreError;
use crate::keys::SealingKeys;
use crate::publication;
use crate::store::Store;

/// What Issue gave.
///
/// `Debug` shows the variant and the record's own `Debug`, which leaves out
/// the licence id, the user and the values.
#[derive(Clone, PartialEq, Eq)]
pub enum Issued {
    /// A new licence: the admin API answers `201` (record 0015).
    New(LicenseRecord),
    /// The licence an earlier Issue with the same `reference`, publication
    /// and `user.id` gave: the admin API answers `200` (record 0015).
    Existing(LicenseRecord),
}

impl Issued {
    /// The licence.
    pub fn record(&self) -> &LicenseRecord {
        match self {
            Self::New(record) | Self::Existing(record) => record,
        }
    }

    /// The licence, taken.
    pub fn into_record(self) -> LicenseRecord {
        match self {
            Self::New(record) | Self::Existing(record) => record,
        }
    }
}

impl fmt::Debug for Issued {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::New(record) => f.debug_tuple("New").field(record).finish(),
            Self::Existing(record) => f.debug_tuple("Existing").field(record).finish(),
        }
    }
}

#[derive(sqlx::FromRow)]
pub(crate) struct LicenseRow {
    pub(crate) id: String,
    pub(crate) publication_id: String,
    pub(crate) reference: Option<String>,
    pub(crate) provider: String,
    pub(crate) kind: String,
    pub(crate) max_end: Option<i64>,
    pub(crate) renew_period: Option<i64>,
    pub(crate) issued: i64,
    pub(crate) updated: Option<i64>,
    pub(crate) rights_print: Option<i64>,
    pub(crate) rights_copy: Option<i64>,
    pub(crate) rights_start: Option<i64>,
    pub(crate) rights_end: Option<i64>,
    pub(crate) publication_href: String,
    pub(crate) publication_type: String,
    pub(crate) publication_title: Option<String>,
    pub(crate) publication_length: i64,
    pub(crate) publication_sha256: Vec<u8>,
    pub(crate) hint_url: String,
    pub(crate) status_url: Option<String>,
    pub(crate) text_hint: String,
    pub(crate) user_id: Option<String>,
    pub(crate) user_email_state: Option<String>,
    pub(crate) user_email: Option<String>,
    pub(crate) user_name_state: Option<String>,
    pub(crate) user_name: Option<String>,
    pub(crate) status: String,
    pub(crate) status_updated: i64,
    pub(crate) ended_at: Option<i64>,
    pub(crate) version: i64,
    pub(crate) certificate_sha256: Option<Vec<u8>>,
}

#[derive(sqlx::FromRow)]
pub(crate) struct MaterialRow {
    pub(crate) license_id: String,
    pub(crate) profile: String,
    pub(crate) position: i64,
    pub(crate) content_key_algorithm: String,
    pub(crate) user_key_algorithm: String,
    pub(crate) kek_id: String,
    pub(crate) nonce: Vec<u8>,
    pub(crate) sealed: Vec<u8>,
}

/// A licence as stored, with the fingerprint of the certificate that last
/// signed it.
pub(crate) struct StoredLicense {
    pub(crate) record: LicenseRecord,
    pub(crate) certificate_sha256: Option<[u8; 32]>,
}

macro_rules! license_columns {
    () => {
        "id, publication_id, reference, provider, kind, max_end, renew_period, issued, updated, \
         rights_print, rights_copy, rights_start, rights_end, publication_href, publication_type, \
         publication_title, publication_length, publication_sha256, hint_url, status_url, \
         text_hint, user_id, user_email_state, user_email, user_name_state, user_name, status, \
         status_updated, ended_at, version"
    };
}

const INSERT_LICENSE: &str = concat!(
    "INSERT INTO licenses (",
    license_columns!(),
    ") VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, \
     $19, $20, $21, $22, $23, $24, $25, $26, $27, $28, $29, $30)"
);
const LICENSE_BY_ID: &str = concat!(
    "SELECT ",
    license_columns!(),
    ", certificate_sha256 FROM licenses WHERE id = $1"
);
const LOCK_LICENSE_POSTGRES: &str = concat!(
    "SELECT ",
    license_columns!(),
    ", certificate_sha256 FROM licenses WHERE id = $1 FOR UPDATE"
);
const ID_BY_REFERENCE: &str = "SELECT id FROM licenses WHERE reference = $1";
const UPDATE_LICENSE: &str = "UPDATE licenses SET kind = $1, max_end = $2, renew_period = $3, \
    updated = $4, rights_end = $5, status = $6, status_updated = $7, ended_at = $8, version = $9, \
    user_id = $10, user_email_state = $11, user_email = $12, user_name_state = $13, \
    user_name = $14 WHERE id = $15 AND version = $16";
const RECORD_CERTIFICATE: &str = "UPDATE licenses SET certificate_sha256 = $1 WHERE id = $2";
const INSERT_MATERIAL: &str = "INSERT INTO license_material (license_id, profile, position, \
    content_key_algorithm, user_key_algorithm, kek_id, nonce, sealed) \
    VALUES ($1, $2, $3, $4, $5, $6, $7, $8)";
const MATERIALS: &str = "SELECT license_id, profile, position, content_key_algorithm, \
    user_key_algorithm, kek_id, nonce, sealed FROM license_material \
    WHERE license_id = $1 ORDER BY position";
const DELETE_MATERIALS: &str = "DELETE FROM license_material WHERE license_id = $1";

const MATERIAL_LABEL: &[u8] = b"lcp-store license-material v1";
const MATERIAL_VERSION: u8 = 1;
const CORRUPT_MATERIAL: StoreError = StoreError::CorruptValue {
    column: "license_material.sealed",
};

fn material_ad(license_id: &LicenseId, position: i64, profile: &str) -> Vec<u8> {
    let id = license_id.as_str().as_bytes();
    let position = position.to_string();
    let mut ad =
        Vec::with_capacity(MATERIAL_LABEL.len() + 3 + id.len() + position.len() + profile.len());
    ad.extend_from_slice(MATERIAL_LABEL);
    ad.push(0);
    ad.extend_from_slice(id);
    ad.push(0);
    ad.extend_from_slice(position.as_bytes());
    ad.push(0);
    ad.extend_from_slice(profile.as_bytes());
    ad
}

fn encode_field(out: &mut Vec<u8>, value: Option<&[u8]>) -> Result<(), StoreError> {
    match value {
        None => out.push(0),
        Some(bytes) => {
            let length = u32::try_from(bytes.len())
                .map_err(|_| StoreError::ValueOutOfRange { field: "material" })?;
            out.push(1);
            out.extend_from_slice(&length.to_be_bytes());
            out.extend_from_slice(bytes);
        }
    }
    Ok(())
}

fn encode_material(material: &ProfileMaterial) -> Result<Zeroizing<Vec<u8>>, StoreError> {
    let mut out = Zeroizing::new(vec![MATERIAL_VERSION]);
    encode_field(&mut out, Some(&material.content_key))?;
    encode_field(&mut out, Some(&material.key_check))?;
    encode_field(&mut out, material.email.as_deref())?;
    encode_field(&mut out, material.name.as_deref())?;
    Ok(out)
}

fn decode_field(bytes: &[u8]) -> Result<(Option<Vec<u8>>, &[u8]), StoreError> {
    let (presence, rest) = bytes.split_first().ok_or(CORRUPT_MATERIAL)?;
    match presence {
        0 => Ok((None, rest)),
        1 => {
            let (length, rest) = rest.split_at_checked(4).ok_or(CORRUPT_MATERIAL)?;
            let length = <[u8; 4]>::try_from(length).map_err(|_| CORRUPT_MATERIAL)?;
            let length =
                usize::try_from(u32::from_be_bytes(length)).map_err(|_| CORRUPT_MATERIAL)?;
            let (value, rest) = rest.split_at_checked(length).ok_or(CORRUPT_MATERIAL)?;
            Ok((Some(value.to_vec()), rest))
        }
        _ => Err(CORRUPT_MATERIAL),
    }
}

type MaterialValues = (Vec<u8>, Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>);

fn decode_material(bytes: &[u8]) -> Result<MaterialValues, StoreError> {
    let (version, rest) = bytes.split_first().ok_or(CORRUPT_MATERIAL)?;
    if *version != MATERIAL_VERSION {
        return Err(CORRUPT_MATERIAL);
    }
    let (content_key, rest) = decode_field(rest)?;
    let (key_check, rest) = decode_field(rest)?;
    let (email, rest) = decode_field(rest)?;
    let (name, rest) = decode_field(rest)?;
    if !rest.is_empty() {
        return Err(CORRUPT_MATERIAL);
    }
    match (content_key, key_check) {
        (Some(content_key), Some(key_check)) => Ok((content_key, key_check, email, name)),
        _ => Err(CORRUPT_MATERIAL),
    }
}

fn status_name(status: StoredStatus) -> &'static str {
    match status {
        StoredStatus::Ready => "ready",
        StoredStatus::Active => "active",
        StoredStatus::Returned => "returned",
        StoredStatus::Cancelled => "cancelled",
        StoredStatus::Revoked => "revoked",
    }
}

fn status_from_name(name: &str) -> Result<StoredStatus, StoreError> {
    match name {
        "ready" => Ok(StoredStatus::Ready),
        "active" => Ok(StoredStatus::Active),
        "returned" => Ok(StoredStatus::Returned),
        "cancelled" => Ok(StoredStatus::Cancelled),
        "revoked" => Ok(StoredStatus::Revoked),
        _ => Err(StoreError::CorruptValue {
            column: "licenses.status",
        }),
    }
}

fn field_to_columns(field: Option<&FieldState>) -> (Option<String>, Option<String>) {
    match field {
        None => (None, None),
        Some(FieldState::Encrypted) => (Some("encrypted".to_owned()), None),
        Some(FieldState::Clear(value)) => (Some("clear".to_owned()), Some(value.clone())),
    }
}

fn field_from_columns(
    state: Option<String>,
    value: Option<String>,
    column: &'static str,
) -> Result<Option<FieldState>, StoreError> {
    match (state.as_deref(), value) {
        (None, None) => Ok(None),
        (Some("encrypted"), None) => Ok(Some(FieldState::Encrypted)),
        (Some("clear"), Some(value)) => Ok(Some(FieldState::Clear(value))),
        _ => Err(StoreError::CorruptValue { column }),
    }
}

type KindColumns = (&'static str, Option<i64>, Option<i64>);

fn kind_to_columns(kind: &LicenseKind) -> Result<KindColumns, StoreError> {
    match kind {
        LicenseKind::Purchase => Ok(("purchase", None, None)),
        LicenseKind::Loan(terms) => {
            if terms.renew_period.subsec_nanoseconds() != 0 {
                return Err(StoreError::ValueOutOfRange {
                    field: "renew_period",
                });
            }
            Ok((
                "loan",
                Some(time_to_i64(terms.max_end)),
                Some(terms.renew_period.whole_seconds()),
            ))
        }
    }
}

fn kind_from_columns(
    kind: &str,
    max_end: Option<i64>,
    renew_period: Option<i64>,
) -> Result<LicenseKind, StoreError> {
    match (kind, max_end, renew_period) {
        ("purchase", None, None) => Ok(LicenseKind::Purchase),
        ("loan", Some(max_end), Some(period)) if period > 0 => Ok(LicenseKind::Loan(LoanTerms {
            max_end: time_from_i64(max_end, "licenses.max_end")?,
            renew_period: time::Duration::seconds(period),
        })),
        _ => Err(StoreError::CorruptValue {
            column: "licenses.kind",
        }),
    }
}

fn optional_time(
    value: Option<i64>,
    column: &'static str,
) -> Result<Option<Timestamp>, StoreError> {
    value.map(|t| time_from_i64(t, column)).transpose()
}

fn optional_count(value: Option<i64>, column: &'static str) -> Result<Option<u64>, StoreError> {
    value.map(|v| to_u64(v, column)).transpose()
}

fn to_row(record: &LicenseRecord) -> Result<LicenseRow, StoreError> {
    let (kind, max_end, renew_period) = kind_to_columns(&record.kind)?;
    let (user_email_state, user_email) = field_to_columns(record.user.email.as_ref());
    let (user_name_state, user_name) = field_to_columns(record.user.name.as_ref());
    Ok(LicenseRow {
        id: record.id.as_str().to_owned(),
        publication_id: record.publication_id.clone(),
        reference: record.reference.clone(),
        provider: record.provider.clone(),
        kind: kind.to_owned(),
        max_end,
        renew_period,
        issued: time_to_i64(record.issued),
        updated: record.updated.map(time_to_i64),
        rights_print: record
            .rights
            .print
            .map(|v| to_i64(v, "print"))
            .transpose()?,
        rights_copy: record.rights.copy.map(|v| to_i64(v, "copy")).transpose()?,
        rights_start: record.rights.start.map(time_to_i64),
        rights_end: record.rights.end.map(time_to_i64),
        publication_href: record.publication.href.clone(),
        publication_type: record.publication.media_type.clone(),
        publication_title: record.publication.title.clone(),
        publication_length: to_i64(record.publication.length, "length")?,
        publication_sha256: record.publication.sha256.to_vec(),
        hint_url: record.hint_url.clone(),
        status_url: record.status_url.clone(),
        text_hint: record.text_hint.clone(),
        user_id: record.user.id.clone(),
        user_email_state,
        user_email,
        user_name_state,
        user_name,
        status: status_name(record.status).to_owned(),
        status_updated: time_to_i64(record.status_updated),
        ended_at: record.ended_at.map(time_to_i64),
        version: to_i64(record.version, "version")?,
        certificate_sha256: None,
    })
}

fn open_material(
    keys: &SealingKeys,
    id: &LicenseId,
    index: usize,
    row: MaterialRow,
) -> Result<ProfileMaterial, StoreError> {
    if row.license_id != id.as_str() {
        return Err(StoreError::CorruptValue {
            column: "license_material.license_id",
        });
    }
    if usize::try_from(row.position).ok() != Some(index) {
        return Err(StoreError::CorruptValue {
            column: "license_material.position",
        });
    }
    let key_id = KeyId::new(&row.kek_id).map_err(|_| StoreError::CorruptValue {
        column: "license_material.kek_id",
    })?;
    let nonce =
        <[u8; 12]>::try_from(row.nonce.as_slice()).map_err(|_| StoreError::CorruptValue {
            column: "license_material.nonce",
        })?;
    let sealed = SealedValue {
        key_id,
        nonce,
        ciphertext: row.sealed,
    };
    let opened = keys.open(&sealed, &material_ad(id, row.position, &row.profile))?;
    let (content_key, key_check, email, name) = decode_material(&opened)?;
    Ok(ProfileMaterial {
        profile: row.profile,
        content_key_algorithm: row.content_key_algorithm,
        user_key_algorithm: row.user_key_algorithm,
        content_key,
        key_check,
        email,
        name,
    })
}

fn from_rows(
    row: LicenseRow,
    materials: Vec<MaterialRow>,
    keys: &SealingKeys,
) -> Result<StoredLicense, StoreError> {
    let id = LicenseId::parse(&row.id).map_err(|_| StoreError::CorruptValue {
        column: "licenses.id",
    })?;
    let materials = materials
        .into_iter()
        .enumerate()
        .map(|(index, material)| open_material(keys, &id, index, material))
        .collect::<Result<Vec<_>, _>>()?;
    let publication_sha256 =
        <[u8; 32]>::try_from(row.publication_sha256.as_slice()).map_err(|_| {
            StoreError::CorruptValue {
                column: "licenses.publication_sha256",
            }
        })?;
    let certificate_sha256 = row
        .certificate_sha256
        .map(|bytes| {
            <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| StoreError::CorruptValue {
                column: "licenses.certificate_sha256",
            })
        })
        .transpose()?;
    let record = LicenseRecord {
        id,
        publication_id: row.publication_id,
        reference: row.reference,
        provider: row.provider,
        kind: kind_from_columns(&row.kind, row.max_end, row.renew_period)?,
        issued: time_from_i64(row.issued, "licenses.issued")?,
        updated: optional_time(row.updated, "licenses.updated")?,
        rights: Rights {
            print: optional_count(row.rights_print, "licenses.rights_print")?,
            copy: optional_count(row.rights_copy, "licenses.rights_copy")?,
            start: optional_time(row.rights_start, "licenses.rights_start")?,
            end: optional_time(row.rights_end, "licenses.rights_end")?,
        },
        publication: PublicationLink {
            href: row.publication_href,
            media_type: row.publication_type,
            title: row.publication_title,
            length: to_u64(row.publication_length, "licenses.publication_length")?,
            sha256: publication_sha256,
        },
        hint_url: row.hint_url,
        status_url: row.status_url,
        text_hint: row.text_hint,
        user: UserRecord {
            id: row.user_id,
            email: field_from_columns(
                row.user_email_state,
                row.user_email,
                "licenses.user_email_state",
            )?,
            name: field_from_columns(
                row.user_name_state,
                row.user_name,
                "licenses.user_name_state",
            )?,
        },
        materials,
        status: status_from_name(&row.status)?,
        status_updated: time_from_i64(row.status_updated, "licenses.status_updated")?,
        version: to_u64(row.version, "licenses.version")?,
        ended_at: optional_time(row.ended_at, "licenses.ended_at")?,
    };
    Ok(StoredLicense {
        record,
        certificate_sha256,
    })
}

async fn insert_materials(
    tx: &mut Tx,
    keys: &SealingKeys,
    record: &LicenseRecord,
) -> Result<(), StoreError> {
    for (index, material) in record.materials.iter().enumerate() {
        let position =
            i64::try_from(index).map_err(|_| StoreError::ValueOutOfRange { field: "position" })?;
        let plaintext = encode_material(material)?;
        let sealed = keys.seal(
            &plaintext,
            &material_ad(&record.id, position, &material.profile),
        )?;
        on_tx!(tx, |conn| sqlx::query(INSERT_MATERIAL)
            .bind(record.id.as_str())
            .bind(material.profile.as_str())
            .bind(position)
            .bind(material.content_key_algorithm.as_str())
            .bind(material.user_key_algorithm.as_str())
            .bind(sealed.key_id.as_str())
            .bind(sealed.nonce.to_vec())
            .bind(sealed.ciphertext.as_slice())
            .execute(&mut *conn)
            .await
            .map(|_| ()))?;
    }
    Ok(())
}

pub(crate) async fn insert_license(
    tx: &mut Tx,
    keys: &SealingKeys,
    record: &LicenseRecord,
) -> Result<(), StoreError> {
    let row = to_row(record)?;
    on_tx!(tx, |conn| sqlx::query(INSERT_LICENSE)
        .bind(row.id.as_str())
        .bind(row.publication_id.as_str())
        .bind(row.reference.as_deref())
        .bind(row.provider.as_str())
        .bind(row.kind.as_str())
        .bind(row.max_end)
        .bind(row.renew_period)
        .bind(row.issued)
        .bind(row.updated)
        .bind(row.rights_print)
        .bind(row.rights_copy)
        .bind(row.rights_start)
        .bind(row.rights_end)
        .bind(row.publication_href.as_str())
        .bind(row.publication_type.as_str())
        .bind(row.publication_title.as_deref())
        .bind(row.publication_length)
        .bind(row.publication_sha256.as_slice())
        .bind(row.hint_url.as_str())
        .bind(row.status_url.as_deref())
        .bind(row.text_hint.as_str())
        .bind(row.user_id.as_deref())
        .bind(row.user_email_state.as_deref())
        .bind(row.user_email.as_deref())
        .bind(row.user_name_state.as_deref())
        .bind(row.user_name.as_deref())
        .bind(row.status.as_str())
        .bind(row.status_updated)
        .bind(row.ended_at)
        .bind(row.version)
        .execute(&mut *conn)
        .await
        .map(|_| ()))?;
    insert_materials(tx, keys, record).await
}

pub(crate) async fn load_license(
    tx: &mut Tx,
    keys: &SealingKeys,
    id: &LicenseId,
    lock: bool,
) -> Result<Option<StoredLicense>, StoreError> {
    let sql = if lock {
        by_engine(tx.engine(), LOCK_LICENSE_POSTGRES, LICENSE_BY_ID)
    } else {
        LICENSE_BY_ID
    };
    let row = on_tx!(tx, |conn| sqlx::query_as::<_, LicenseRow>(sql)
        .bind(id.as_str())
        .fetch_optional(&mut *conn)
        .await)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let materials = on_tx!(tx, |conn| sqlx::query_as::<_, MaterialRow>(MATERIALS)
        .bind(id.as_str())
        .fetch_all(&mut *conn)
        .await)?;
    from_rows(row, materials, keys).map(Some)
}

async fn load_by_reference(
    tx: &mut Tx,
    keys: &SealingKeys,
    reference: &str,
) -> Result<Option<StoredLicense>, StoreError> {
    let id: Option<String> = on_tx!(tx, |conn| sqlx::query_scalar(ID_BY_REFERENCE)
        .bind(reference)
        .fetch_optional(&mut *conn)
        .await)?;
    let Some(id) = id else {
        return Ok(None);
    };
    let id = LicenseId::parse(&id).map_err(|_| StoreError::CorruptValue {
        column: "licenses.id",
    })?;
    load_license(tx, keys, &id, false).await
}

pub(crate) async fn update_license(
    tx: &mut Tx,
    record: &LicenseRecord,
    old_version: u64,
) -> Result<(), StoreError> {
    let row = to_row(record)?;
    let old_version = to_i64(old_version, "version")?;
    let changed = on_tx!(tx, |conn| sqlx::query(UPDATE_LICENSE)
        .bind(row.kind.as_str())
        .bind(row.max_end)
        .bind(row.renew_period)
        .bind(row.updated)
        .bind(row.rights_end)
        .bind(row.status.as_str())
        .bind(row.status_updated)
        .bind(row.ended_at)
        .bind(row.version)
        .bind(row.user_id.as_deref())
        .bind(row.user_email_state.as_deref())
        .bind(row.user_email.as_deref())
        .bind(row.user_name_state.as_deref())
        .bind(row.user_name.as_deref())
        .bind(row.id.as_str())
        .bind(old_version)
        .execute(&mut *conn)
        .await
        .map(|r| r.rows_affected()))?;
    if changed == 1 {
        Ok(())
    } else {
        Err(StoreError::ConcurrentUpdate)
    }
}

pub(crate) async fn replace_materials(
    tx: &mut Tx,
    keys: &SealingKeys,
    record: &LicenseRecord,
) -> Result<(), StoreError> {
    on_tx!(tx, |conn| sqlx::query(DELETE_MATERIALS)
        .bind(record.id.as_str())
        .execute(&mut *conn)
        .await
        .map(|_| ()))?;
    insert_materials(tx, keys, record).await
}

fn answer_repeat(existing: LicenseRecord, request: &IssueRequest) -> Result<Issued, StoreError> {
    repeated_issue(&existing, request)
        .map(|()| Issued::Existing(existing))
        .map_err(|_| StoreError::ReferenceConflict)
}

impl Store {
    /// Issues a licence, or answers a repeated `reference`, in one
    /// transaction.
    ///
    /// The store takes no decision of its own: the rules are
    /// [`issue`](lcp_license::issue::issue) and
    /// [`repeated_issue`](lcp_license::lifecycle::repeated_issue). It locks
    /// the publication row; when `request.reference` is set and a licence has
    /// it, it answers the repeat before it looks at the withdrawal (records
    /// 0015 and 0022); it refuses a withdrawn publication, and a
    /// `request.publication` whose `media_type`, `length` or `sha256` is not
    /// the row's; it opens the Content Key, issues at `now` and writes the
    /// licence with its material sealed. Two Issues with one new `reference` are settled by the unique
    /// index: the loser reads the winner's licence and answers as for a
    /// repeat.
    ///
    /// The caller builds `request.publication` from the
    /// [`PublicationRecord`](crate::publication::PublicationRecord): its
    /// `media_type`, `size` as `length`, `sha256` and public URL.
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidText`] or [`StoreError::TooLong`] for a
    /// `publication_id`, `reference` or `user.id` refused before any SQL;
    /// [`StoreError::PublicationNotFound`]; [`StoreError::ReferenceConflict`]
    /// when the reference belongs to a licence of another publication or
    /// `user.id`; [`StoreError::PublicationWithdrawn`];
    /// [`StoreError::PublicationMismatch`];
    /// [`StoreError::Issue`] when [`issue`](lcp_license::issue::issue) refuses
    /// the request; [`StoreError::ValueOutOfRange`] for a value the database
    /// cannot store; [`StoreError::UnknownKeyId`],
    /// [`StoreError::SealedValueDoesNotOpen`] and
    /// [`StoreError::CorruptValue`] for stored values that cannot be read;
    /// [`StoreError::Database`] when the database fails.
    pub async fn issue_license(
        &self,
        request: IssueRequest,
        user_key: &UserKey,
        profiles: &Profiles,
        settings: &IssueSettings,
        now: Timestamp,
    ) -> Result<Issued, StoreError> {
        check_text(&request.publication_id, "publication_id", SHORT_TEXT)?;
        if let Some(reference) = &request.reference {
            check_text(reference, "reference", SHORT_TEXT)?;
        }
        if let Some(user_id) = &request.user.id {
            check_text(user_id, "user.id", SHORT_TEXT)?;
        }
        match self
            .issue_once(&request, user_key, profiles, settings, now)
            .await
        {
            Err(error) if error.is_unique_violation() => {
                let Some(reference) = request.reference.as_deref() else {
                    return Err(error);
                };
                match self.stored_by_reference(reference).await? {
                    Some(existing) => answer_repeat(existing.record, &request),
                    None => Err(error),
                }
            }
            other => other,
        }
    }

    async fn issue_once(
        &self,
        request: &IssueRequest,
        user_key: &UserKey,
        profiles: &Profiles,
        settings: &IssueSettings,
        now: Timestamp,
    ) -> Result<Issued, StoreError> {
        let mut tx = self.pool.begin_write().await?;
        match self
            .issue_in(&mut tx, request, user_key, profiles, settings, now)
            .await
        {
            Ok(Issued::New(record)) => {
                tx.commit().await?;
                Ok(Issued::New(record))
            }
            Ok(existing) => {
                drop(tx);
                Ok(existing)
            }
            Err(error) => {
                drop(tx);
                Err(error)
            }
        }
    }

    async fn issue_in(
        &self,
        tx: &mut Tx,
        request: &IssueRequest,
        user_key: &UserKey,
        profiles: &Profiles,
        settings: &IssueSettings,
        now: Timestamp,
    ) -> Result<Issued, StoreError> {
        let row = publication::lock_publication(tx, &request.publication_id)
            .await?
            .ok_or(StoreError::PublicationNotFound)?;
        if let Some(reference) = request.reference.as_deref()
            && let Some(existing) = load_by_reference(tx, &self.keys, reference).await?
        {
            return answer_repeat(existing.record, request);
        }
        if publication::is_withdrawn(&row) {
            return Err(StoreError::PublicationWithdrawn);
        }
        if !publication::link_matches(&row, &request.publication) {
            return Err(StoreError::PublicationMismatch);
        }
        let content_key = publication::open_content_key(&self.keys, &row)?;
        let record = issue(
            request.clone(),
            &content_key,
            user_key,
            profiles,
            settings,
            now.as_datetime(),
        )?;
        insert_license(tx, &self.keys, &record).await?;
        Ok(Issued::New(record))
    }

    async fn stored_by_reference(
        &self,
        reference: &str,
    ) -> Result<Option<StoredLicense>, StoreError> {
        let mut tx = self.pool.begin_read().await?;
        let stored = load_by_reference(&mut tx, &self.keys, reference).await?;
        tx.rollback().await?;
        Ok(stored)
    }

    /// The licence with this id, if there is one, read in one read
    /// transaction with its material opened.
    ///
    /// # Errors
    ///
    /// [`StoreError::UnknownKeyId`] and [`StoreError::SealedValueDoesNotOpen`]
    /// for material that does not open, a value moved from another row
    /// included; [`StoreError::CorruptValue`] for a row that cannot be read;
    /// [`StoreError::Database`] when the database fails.
    pub async fn license(&self, id: &LicenseId) -> Result<Option<LicenseRecord>, StoreError> {
        let mut tx = self.pool.begin_read().await?;
        let stored = load_license(&mut tx, &self.keys, id, false).await?;
        tx.rollback().await?;
        Ok(stored.map(|s| s.record))
    }

    /// The licence with this operator reference, if there is one.
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidText`] or [`StoreError::TooLong`] for a reference
    /// refused before any SQL; the errors of [`Store::license`] otherwise.
    pub async fn license_by_reference(
        &self,
        reference: &str,
    ) -> Result<Option<LicenseRecord>, StoreError> {
        check_text(reference, "reference", SHORT_TEXT)?;
        Ok(self.stored_by_reference(reference).await?.map(|s| s.record))
    }

    /// Keeps the SHA-256 of the certificate that signed the licence, as
    /// [`render_license`](lcp_license::render::render_license) returns it, so
    /// that a rotation or revocation of the certificate can find the licences
    /// it affects (architecture proposal, Private key, certificate and
    /// revocation).
    ///
    /// The fingerprint is metadata: `version` does not change.
    ///
    /// # Errors
    ///
    /// [`StoreError::LicenseNotFound`] when no licence has the id;
    /// [`StoreError::Database`] when the database fails.
    pub async fn record_certificate(
        &self,
        id: &LicenseId,
        sha256: [u8; 32],
    ) -> Result<(), StoreError> {
        let changed = on_pool!(&self.pool, |executor| sqlx::query(RECORD_CERTIFICATE)
            .bind(sha256.as_slice())
            .bind(id.as_str())
            .execute(executor)
            .await
            .map(|r| r.rows_affected()))?;
        if changed == 0 {
            return Err(StoreError::LicenseNotFound);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn material(email: bool, name: bool) -> ProfileMaterial {
        ProfileMaterial {
            profile: "http://readium.org/lcp/basic-profile".to_owned(),
            content_key_algorithm: "a".to_owned(),
            user_key_algorithm: "b".to_owned(),
            content_key: vec![1; 64],
            key_check: vec![2; 48],
            email: email.then(|| vec![3; 32]),
            name: name.then(Vec::new),
        }
    }

    #[test]
    fn material_round_trip() {
        for (email, name) in [(true, true), (false, false), (true, false), (false, true)] {
            let m = material(email, name);
            let encoded = encode_material(&m).unwrap();
            let (content_key, key_check, e, n) = decode_material(&encoded).unwrap();
            assert_eq!(content_key, m.content_key);
            assert_eq!(key_check, m.key_check);
            assert_eq!(e, m.email);
            assert_eq!(n, m.name);
        }
    }

    #[test]
    fn material_layout() {
        let mut m = material(false, false);
        m.content_key = vec![0xaa];
        m.key_check = vec![0xbb, 0xcc];
        let encoded = encode_material(&m).unwrap();
        assert_eq!(
            encoded.as_slice(),
            [1, 1, 0, 0, 0, 1, 0xaa, 1, 0, 0, 0, 2, 0xbb, 0xcc, 0, 0]
        );
    }

    #[test]
    fn malformed_material_is_corrupt() {
        let good = encode_material(&material(true, true)).unwrap().to_vec();
        let mut trailing = good.clone();
        trailing.push(0);
        let mut truncated = good;
        truncated.pop();
        let cases: [(&str, Vec<u8>); 9] = [
            ("empty", vec![]),
            ("version 2", vec![2, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]),
            ("presence 2", vec![1, 2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]),
            ("length past the end", vec![1, 1, 0, 0, 0, 9, 1]),
            ("cut after content_key", vec![1, 1, 0, 0, 0, 1, 7]),
            ("no key_check", vec![1, 1, 0, 0, 0, 1, 7, 0, 0, 0]),
            ("no content_key", vec![1, 0, 1, 0, 0, 0, 0, 0, 0]),
            ("trailing byte", trailing),
            ("truncated", truncated),
        ];
        for (label, case) in cases {
            assert!(
                matches!(
                    decode_material(&case),
                    Err(StoreError::CorruptValue {
                        column: "license_material.sealed"
                    })
                ),
                "{label}"
            );
        }
        assert!(matches!(
            decode_material(&[1, 1, 0, 0]),
            Err(StoreError::CorruptValue { .. })
        ));
    }

    #[test]
    fn material_associated_data() {
        let id = LicenseId::parse("00000000-0000-4000-8000-000000000001").unwrap();
        assert_eq!(
            material_ad(&id, 0, "p"),
            b"lcp-store license-material v1\x0000000000-0000-4000-8000-000000000001\x000\x00p"
        );
        assert_eq!(
            material_ad(&id, 12, "urn:x"),
            b"lcp-store license-material v1\x0000000000-0000-4000-8000-000000000001\x0012\x00urn:x"
        );
    }

    #[test]
    fn fractional_renew_period_is_out_of_range() {
        let kind = LicenseKind::Loan(LoanTerms {
            max_end: Timestamp::from_datetime(time::OffsetDateTime::UNIX_EPOCH).unwrap(),
            renew_period: time::Duration::milliseconds(1500),
        });
        assert!(matches!(
            kind_to_columns(&kind),
            Err(StoreError::ValueOutOfRange {
                field: "renew_period"
            })
        ));
    }

    #[test]
    fn corrupt_columns() {
        assert!(matches!(
            field_from_columns(Some("clear".to_owned()), None, "c"),
            Err(StoreError::CorruptValue { column: "c" })
        ));
        assert!(matches!(
            field_from_columns(None, Some("x".to_owned()), "c"),
            Err(StoreError::CorruptValue { column: "c" })
        ));
        assert!(matches!(
            kind_from_columns("loan", Some(0), None),
            Err(StoreError::CorruptValue { .. })
        ));
        assert!(matches!(
            kind_from_columns("purchase", Some(0), Some(1)),
            Err(StoreError::CorruptValue { .. })
        ));
        assert!(matches!(
            status_from_name("expired"),
            Err(StoreError::CorruptValue { .. })
        ));
    }

    proptest! {
        #[test]
        fn decode_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..256)) {
            let _ = decode_material(&bytes);
        }

        #[test]
        fn decode_never_panics_after_a_valid_prefix(
            tail in proptest::collection::vec(any::<u8>(), 0..64),
        ) {
            let mut bytes = vec![1, 1, 0, 0, 0, 1, 0xaa];
            bytes.extend(tail);
            let _ = decode_material(&bytes);
        }
    }
}
