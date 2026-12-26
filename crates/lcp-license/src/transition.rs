//! The five transitions of a licence: register, renew and return, which a
//! reading app asks for (LSD §3.3 to §3.5), and revoke and cancel, which the
//! provider takes (LSD §2.3), each with its event (LSD §2.7).
//!
//! The rules are records 0014, 0015 and 0021. Each function decides on the
//! status at `now`, never changes its argument, and gives what to store or why
//! the action is refused.

use lcp_protocol::problem::LsdProblem;
use lcp_protocol::status::{EventType, Status};
use lcp_protocol::timestamp::Timestamp;
use time::Duration;

use crate::lifecycle::{
    Client, ClientValue, Device, LicenseEvent, Policy, Refusal, Registrations, Transition,
    license_updated, status_at,
};
use crate::record::{LicenseKind, LicenseRecord, LoanTerms, StoredStatus};

/// The least that a renewal asking for an end adds to a loan, so that a client
/// cannot grow the events of a Status Document one second at a time (record
/// 0021).
const LEAST_EXTENSION: Duration = Duration::HOUR;

/// What a renewal asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenewRequest {
    /// The end asked for: the `end` parameter.
    pub end: Option<Timestamp>,
    /// What the client sent about itself.
    pub client: Client,
    /// The provider's renewal that may exceed the loan's maximum end (record
    /// 0014). It is never set from a reader's request.
    pub beyond_maximum: bool,
}

/// Registers the device `id`, called `name`, and makes the licence `active`
/// (LSD §3.3).
///
/// `registrations` is what the caller reads about the licence's devices while
/// it holds the licence's lock. A device already registered moves only
/// `updated.status`: there is no event and no device to add.
///
/// # Errors
///
/// [`LsdProblem::Registration`] when the licence is neither `ready` nor
/// `active`, or when the device is new and `policy.max_devices` are registered.
pub fn register(
    record: &LicenseRecord,
    id: ClientValue,
    name: ClientValue,
    registrations: Registrations,
    policy: Policy,
    now: Timestamp,
) -> Result<Transition, Refusal> {
    let open = matches!(status_at(record, now), Status::Ready | Status::Active);
    let over_cap = !registrations.known && registrations.count >= policy.max_devices;
    if !open || over_cap {
        return Err(Refusal::Interaction(LsdProblem::Registration));
    }
    let mut next = changed(record, now);
    next.status = StoredStatus::Active;
    if registrations.known {
        return Ok(Transition {
            record: next,
            event: None,
            new_device: None,
            changed: true,
        });
    }
    let client = Client {
        id: Some(id.clone()),
        name: Some(name.clone()),
    };
    Ok(Transition {
        new_device: Some(Device {
            id,
            name,
            first_registered: now,
        }),
        ..accepted(next, EventType::Register, client, now)
    })
}

/// Moves the end of a loan later (LSD §3.5).
///
/// Without an end asked for, the loan's renewal period is added to the current
/// end. Either way the new end is at most the loan's maximum end, unless
/// `beyond_maximum` is set, which raises that maximum to a new end past it.
///
/// # Errors
///
/// [`LsdProblem::Renew`] on a purchase, on a licence neither `ready` nor
/// `active`, on a loan already at its maximum end (unless `beyond_maximum`) and
/// when `beyond_maximum` adds a period that leaves the year 9999;
/// [`LsdProblem::RenewDate`] when the end asked for is not after both `now` and
/// the current end, or, unless `beyond_maximum` is set, is less than an hour
/// after the current end and before the maximum end; and [`LsdProblem::Server`]
/// for a loan without an end.
pub fn renew(
    record: &LicenseRecord,
    request: &RenewRequest,
    now: Timestamp,
) -> Result<Transition, Refusal> {
    let refused = Refusal::Interaction(LsdProblem::Renew);
    let LicenseKind::Loan(terms) = record.kind else {
        return Err(refused);
    };
    if !matches!(status_at(record, now), Status::Ready | Status::Active) {
        return Err(refused);
    }
    let current = record
        .rights
        .end
        .ok_or(Refusal::Interaction(LsdProblem::Server))?;
    if !request.beyond_maximum && current >= terms.max_end {
        return Err(refused);
    }
    let wanted = match request.end {
        Some(end)
            if end <= current.max(now)
                || (!request.beyond_maximum
                    && end < terms.max_end
                    && end.as_datetime() - current.as_datetime() < LEAST_EXTENSION) =>
        {
            return Err(Refusal::Interaction(LsdProblem::RenewDate));
        }
        Some(end) => Some(end),
        None => later(current, terms.renew_period),
    };
    let end = if request.beyond_maximum {
        wanted.ok_or(refused)?
    } else {
        wanted.map_or(terms.max_end, |wanted| wanted.min(terms.max_end))
    };

    let mut next = changed(record, now);
    next.rights.end = Some(end);
    next.updated = Some(moved(license_updated(record), now));
    if end > terms.max_end {
        next.kind = LicenseKind::Loan(LoanTerms {
            max_end: end,
            ..terms
        });
    }
    let client = request.client.clone();
    Ok(accepted(next, EventType::Renew, client, now))
}

/// Ends a loan at the user's request (LSD §3.4): an `active` one becomes
/// `returned` and a `ready` one `cancelled`.
///
/// # Errors
///
/// [`LsdProblem::Return`] on a purchase or a `revoked` licence,
/// [`LsdProblem::ReturnExpired`] on an `expired` one and
/// [`LsdProblem::ReturnAlready`] on a `returned` or `cancelled` one.
pub fn return_license(
    record: &LicenseRecord,
    client: Client,
    now: Timestamp,
) -> Result<Transition, Refusal> {
    if record.kind == LicenseKind::Purchase {
        return Err(Refusal::Interaction(LsdProblem::Return));
    }
    let status = match status_at(record, now) {
        Status::Ready => StoredStatus::Cancelled,
        Status::Active => StoredStatus::Returned,
        Status::Expired => return Err(Refusal::Interaction(LsdProblem::ReturnExpired)),
        Status::Returned | Status::Cancelled => {
            return Err(Refusal::Interaction(LsdProblem::ReturnAlready));
        }
        Status::Revoked => return Err(Refusal::Interaction(LsdProblem::Return)),
    };
    let next = ended(record, status, now);
    Ok(accepted(next, EventType::Return, client, now))
}

/// Ends a licence at the provider's decision, a purchase too (LSD §2.3): an
/// `active` one becomes `revoked` and a `ready` one `cancelled`. Revoking a
/// `revoked` licence succeeds and changes nothing.
///
/// # Errors
///
/// [`Refusal::Conflict`] on an `expired`, `returned` or `cancelled` licence.
pub fn revoke(record: &LicenseRecord, now: Timestamp) -> Result<Transition, Refusal> {
    let (status, event_type) = match status_at(record, now) {
        Status::Ready => (StoredStatus::Cancelled, EventType::Cancel),
        Status::Active => (StoredStatus::Revoked, EventType::Revoke),
        Status::Revoked => {
            return Ok(Transition {
                record: record.clone(),
                event: None,
                new_device: None,
                changed: false,
            });
        }
        Status::Expired | Status::Returned | Status::Cancelled => return Err(Refusal::Conflict),
    };
    let next = ended(record, status, now);
    Ok(accepted(next, event_type, Client::default(), now))
}

/// Cancels a licence that no device has registered (LSD §2.3).
///
/// # Errors
///
/// [`Refusal::Conflict`] unless the licence is `ready`.
pub fn cancel(record: &LicenseRecord, now: Timestamp) -> Result<Transition, Refusal> {
    if status_at(record, now) != Status::Ready {
        return Err(Refusal::Conflict);
    }
    let next = ended(record, StoredStatus::Cancelled, now);
    Ok(accepted(next, EventType::Cancel, Client::default(), now))
}

fn accepted(
    record: LicenseRecord,
    event_type: EventType,
    client: Client,
    now: Timestamp,
) -> Transition {
    Transition {
        record,
        event: Some(LicenseEvent {
            event_type,
            timestamp: now,
            client,
        }),
        new_device: None,
        changed: true,
    }
}

fn changed(record: &LicenseRecord, now: Timestamp) -> LicenseRecord {
    let mut next = record.clone();
    next.status_updated = moved(record.status_updated, now);
    next.version = record.version.saturating_add(1);
    next
}

fn ended(record: &LicenseRecord, status: StoredStatus, now: Timestamp) -> LicenseRecord {
    let mut next = changed(record, now);
    next.status = status;
    next.rights.end = Some(now);
    next.updated = Some(moved(license_updated(record), now));
    next.ended_at = Some(now);
    next
}

// A timestamp moves strictly forward (record 0021), so that a client comparing two sees a change
// made within the same second, or while the clock is behind. The last second of 9999 stays.
fn moved(previous: Timestamp, now: Timestamp) -> Timestamp {
    now.max(later(previous, Duration::SECOND).unwrap_or(previous))
}

fn later(time: Timestamp, by: Duration) -> Option<Timestamp> {
    let sum = time.as_datetime().checked_add(by)?;
    Timestamp::from_datetime(sum).ok()
}
