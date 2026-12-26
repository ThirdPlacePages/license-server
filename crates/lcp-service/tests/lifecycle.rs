//! Tests of the lifecycle use cases: the Status Document, register, renew
//! and return from the raw query string, and the operator's transitions
//! (LSD §2 and §3; records 0014 and 0021).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use common::{TestService, at, on_both_engines, purchase_request};
use lcp_license::record::{LicenseId, LicenseKind};
use lcp_protocol::problem::{LsdProblem, ProblemType};
use lcp_protocol::status::Status;
use lcp_protocol::timestamp::Timestamp;
use lcp_service::error::{AdminError, ConflictReason, ReaderError, Resource};
use lcp_service::lifecycle::StatusView;
use lcp_store::store::Engine;
use serde_json::Value;
use time::{Duration, OffsetDateTime};

on_both_engines!(
    loan_flow,
    purchase_refuses_renew_and_return,
    registration_rules,
    unknown_and_malformed_ids,
    return_of_ready_loan_cancels,
    admin_transitions,
);

const UNKNOWN_ID: &str = "0b9a4c2e-1f3d-4e5a-8b6c-7d8e9f0a1b2c";
const REFUSED_END: &str = "earlier than one hour after the current end";

const SCHEMAS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../lcp-protocol/tests/fixtures/readium/schema/"
);

fn schema(name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(format!("{SCHEMAS}{name}")).unwrap()).unwrap()
}

/// The Readium status schema, read by path.
fn status_schema() -> jsonschema::Validator {
    let registry = jsonschema::Registry::new()
        .add(
            "https://readium.org/lcp-specs/schema/link.schema.json",
            schema("link.schema.json"),
        )
        .unwrap()
        .prepare()
        .unwrap();
    jsonschema::draft7::options()
        .offline()
        .should_validate_formats(true)
        .with_registry(&registry)
        .build(&schema("status.schema.json"))
        .unwrap()
}

fn json(view: &StatusView) -> Value {
    serde_json::from_slice(&view.bytes).unwrap()
}

fn rels(document: &Value) -> Vec<String> {
    document["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|link| link["rel"].as_str().unwrap().to_owned())
        .collect()
}

fn events(document: &Value) -> Vec<Value> {
    document
        .get("events")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn assert_problem(error: &ReaderError, status: u16, problem_type: ProblemType) {
    assert_eq!(error.status(), status, "{error:?}");
    assert_eq!(error.problem().problem_type(), &problem_type, "{error:?}");
}

fn lsd(problem: LsdProblem) -> ProblemType {
    ProblemType::Lsd(problem)
}

fn query_end(time: Timestamp) -> String {
    format!("end={time}")
}

async fn end_of(service: &TestService, id: &str) -> Timestamp {
    service
        .service
        .license(id)
        .await
        .unwrap()
        .state
        .record
        .rights
        .end
        .unwrap()
}

/// The licence's version and number of events, which a refusal leaves as
/// they are.
async fn footprint(service: &TestService, id: &str) -> (u64, usize) {
    let view = service.service.license(id).await.unwrap();
    (view.state.record.version, view.state.events.len())
}

async fn loan_flow(engine: Engine) {
    let service = TestService::new(engine).await;
    let issued = service.issue_loan(None).await;
    let id = issued.record.id.as_str().to_owned();
    let LicenseKind::Loan(terms) = issued.record.kind else {
        panic!("a loan");
    };
    let schema = status_schema();

    let ready = service.service.status_document(&id).await.unwrap();
    assert_eq!(ready.status, Status::Ready);
    let document = json(&ready);
    assert!(schema.is_valid(&document), "{document}");
    assert_eq!(document["id"], id.as_str());
    assert_eq!(document["status"], "ready");
    assert_eq!(rels(&document), ["license", "register", "renew", "return"]);

    let active = service
        .service
        .register(&id, Some("id=dev-1&name=Phone"))
        .await
        .unwrap();
    assert_eq!(active.status, Status::Active);
    let document = json(&active);
    assert!(schema.is_valid(&document), "{document}");
    let registered = events(&document);
    assert_eq!(registered.len(), 1);
    assert_eq!(registered[0]["type"], "register");
    assert_eq!(registered[0]["id"], "dev-1");
    assert_eq!(registered[0]["name"], "Phone");

    let again = service
        .service
        .register(&id, Some("id=dev-1&name=Phone"))
        .await
        .unwrap();
    assert_eq!(again.status, Status::Active);
    assert_eq!(events(&json(&again)).len(), 1);

    let before = end_of(&service, &id).await;
    let renewed = service.service.renew(&id, None).await.unwrap();
    assert_eq!(renewed.status, Status::Active);
    assert!(schema.is_valid(&json(&renewed)));
    let after = end_of(&service, &id).await;
    assert_eq!(
        after.as_datetime() - before.as_datetime(),
        Duration::days(7)
    );

    let fresh = service.service.fresh_license(&id).await.unwrap();
    assert!(fresh.version > issued.record.version);
    let report = service.verify(&fresh.bytes);
    assert!(report.is_valid(), "{report:?}");
    let licence: Value = serde_json::from_slice(&fresh.bytes).unwrap();
    let issued_at = licence["issued"].as_str().unwrap();
    let updated_at = licence["updated"].as_str().unwrap();
    assert!(updated_at > issued_at, "{updated_at} after {issued_at}");
    assert_eq!(licence["rights"]["end"], after.to_string().as_str());

    let earlier = at(before.as_datetime() - Duration::days(1));
    let refused = service
        .service
        .renew(&id, Some(&query_end(earlier)))
        .await
        .unwrap_err();
    assert_problem(&refused, 403, lsd(LsdProblem::RenewDate));

    let beyond = at(terms.max_end.as_datetime() + Duration::days(30));
    let capped = service
        .service
        .renew(&id, Some(&query_end(beyond)))
        .await
        .unwrap();
    assert_eq!(end_of(&service, &id).await, terms.max_end);
    let document = json(&capped);
    assert!(schema.is_valid(&document), "{document}");
    assert_eq!(rels(&document), ["license", "register", "return"]);
    assert!(document.get("potential_rights").is_none());

    let returned = service.service.return_license(&id, None).await.unwrap();
    assert_eq!(returned.status, Status::Returned);
    let document = json(&returned);
    assert!(schema.is_valid(&document), "{document}");
    assert_eq!(rels(&document), ["license"]);
    assert_eq!(events(&document).last().unwrap()["type"], "return");

    let again = service.service.return_license(&id, None).await.unwrap_err();
    assert_problem(&again, 403, lsd(LsdProblem::ReturnAlready));
}

async fn purchase_refuses_renew_and_return(engine: Engine) {
    let service = TestService::new(engine).await;
    let publication = service.add_epub(None).await;
    let issued = service
        .service
        .issue_license(purchase_request(&publication.record.id, None, "user-1"))
        .await
        .unwrap();
    let id = issued.record.id.as_str();
    let document = json(&service.service.status_document(id).await.unwrap());
    assert_eq!(rels(&document), ["license", "register"]);
    let renew = service.service.renew(id, None).await.unwrap_err();
    assert_problem(&renew, 400, lsd(LsdProblem::Renew));
    let ret = service
        .service
        .return_license(id, Some("id=dev-1&name=Phone"))
        .await
        .unwrap_err();
    assert_problem(&ret, 400, lsd(LsdProblem::Return));
    assert_eq!(footprint(&service, id).await, (issued.record.version, 0));
}

async fn registration_rules(engine: Engine) {
    let service = TestService::with_settings(engine, |settings| settings.max_devices = 2).await;
    let issued = service.issue_loan(None).await;
    let id = issued.record.id.as_str();
    let registration = lsd(LsdProblem::Registration);

    let long = "a".repeat(256);
    let too_long_id = format!("id={long}&name=Phone");
    let refused = [
        None,
        Some("id=dev-1"),
        Some("name=Phone"),
        Some("id=dev-1&id=dev-2&name=Phone"),
        Some("id=dev-1&name=&name=Phone"),
        Some("id=dev-1&name=Pho%0Ane"),
        Some(too_long_id.as_str()),
        Some("id=%G1&name=Phone"),
        Some("id=dev-1&name=%E2%80%A8"),
    ];
    let before = footprint(&service, id).await;
    for query in refused {
        let error = service.service.register(id, query).await.unwrap_err();
        assert_problem(&error, 400, registration.clone());
        assert_eq!(footprint(&service, id).await, before, "{query:?}");
    }
    let huge = format!("id=dev-1&name={}", "a".repeat(9000));
    let error = service.service.register(id, Some(&huge)).await.unwrap_err();
    assert_problem(&error, 414, ProblemType::AboutBlank);
    assert_eq!(footprint(&service, id).await, before);

    let max = format!("id={}&name=Phone", "a".repeat(255));
    service.service.register(id, Some(&max)).await.unwrap();
    service
        .service
        .register(id, Some("id=dev-2&name=Tablet+Two"))
        .await
        .unwrap();
    let full = footprint(&service, id).await;
    let over = service
        .service
        .register(id, Some("id=dev-3&name=Laptop"))
        .await
        .unwrap_err();
    assert_problem(&over, 400, registration);
    assert_eq!(footprint(&service, id).await, full);
    let known = service
        .service
        .register(id, Some("id=dev-2&name=Tablet+Two"))
        .await
        .unwrap();
    assert_eq!(known.status, Status::Active);
    let document = json(&known);
    let last = events(&document).last().cloned().unwrap();
    assert_eq!(last["name"], "Tablet Two");
    let status = service.service.license_status(id).await.unwrap();
    assert_eq!(status.devices.len(), 2);
}

async fn unknown_and_malformed_ids(engine: Engine) {
    let service = TestService::new(engine).await;
    let issued = service.issue_loan(None).await;
    let known = issued.record.id.as_str();
    let before = service.service.license(known).await.unwrap().state;

    let upper = known.to_uppercase();
    let long = "a".repeat(300);
    for id in [
        UNKNOWN_ID,
        "..%2F..",
        "../..",
        upper.as_str(),
        long.as_str(),
        "",
    ] {
        let error = service.service.status_document(id).await.unwrap_err();
        assert_problem(&error, 404, ProblemType::AboutBlank);
        let error = service
            .service
            .register(id, Some("id=dev-1&name=Phone"))
            .await
            .unwrap_err();
        assert_problem(&error, 404, lsd(LsdProblem::Registration));
        let error = service.service.renew(id, None).await.unwrap_err();
        assert_problem(&error, 404, lsd(LsdProblem::Renew));
        let error = service.service.return_license(id, None).await.unwrap_err();
        assert_problem(&error, 404, lsd(LsdProblem::Return));
        assert!(matches!(
            service.service.license_status(id).await.unwrap_err(),
            AdminError::NotFound {
                resource: Resource::License
            }
        ));
        assert!(matches!(
            service.service.revoke(id).await.unwrap_err(),
            AdminError::NotFound {
                resource: Resource::License
            }
        ));
    }
    assert_eq!(service.service.license(known).await.unwrap().state, before);
    let store = service.store().await;
    assert!(
        store
            .license_state(&LicenseId::parse(UNKNOWN_ID).unwrap())
            .await
            .unwrap()
            .is_none()
    );
    store.close().await;
}

async fn return_of_ready_loan_cancels(engine: Engine) {
    let service = TestService::new(engine).await;
    let issued = service.issue_loan(None).await;
    let id = issued.record.id.as_str();
    let view = service
        .service
        .return_license(id, Some("id=dev-1&name=Phone"))
        .await
        .unwrap();
    assert_eq!(view.status, Status::Cancelled);
    let document = json(&view);
    assert!(status_schema().is_valid(&document));
    assert_eq!(rels(&document), ["license"]);
    let events = events(&document);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["type"], "return");
    assert_eq!(events[0]["id"], "dev-1");
    let again = service.service.return_license(id, None).await.unwrap_err();
    assert_problem(&again, 403, lsd(LsdProblem::ReturnAlready));
}

async fn admin_transitions(engine: Engine) {
    let service = TestService::new(engine).await;

    let active = service.issue_loan(None).await;
    let active_id = active.record.id.as_str();
    service
        .service
        .register(active_id, Some("id=dev-1&name=Phone"))
        .await
        .unwrap();
    let revoked = service.service.revoke(active_id).await.unwrap();
    assert_eq!(revoked.status, Status::Revoked);
    assert_eq!(revoked.state.events.len(), 2);
    let again = service.service.revoke(active_id).await.unwrap();
    assert_eq!(again.status, Status::Revoked);
    assert_eq!(again.state.events.len(), 2);
    assert_eq!(again.state.record.version, revoked.state.record.version);
    assert!(matches!(
        service.service.cancel(active_id).await.unwrap_err(),
        AdminError::Conflict {
            reason: ConflictReason::StatusForbids
        }
    ));
    let reader = service
        .service
        .return_license(active_id, None)
        .await
        .unwrap_err();
    assert_problem(&reader, 400, lsd(LsdProblem::Return));

    let ready = service.issue_loan(None).await;
    let cancelled = service
        .service
        .revoke(ready.record.id.as_str())
        .await
        .unwrap();
    assert_eq!(cancelled.status, Status::Cancelled);
    assert_eq!(cancelled.state.events.len(), 1);

    let ready = service.issue_loan(None).await;
    let cancelled = service
        .service
        .cancel(ready.record.id.as_str())
        .await
        .unwrap();
    assert_eq!(cancelled.status, Status::Cancelled);

    let renewable = service.issue_loan(None).await;
    let renewable_id = renewable.record.id.as_str();
    let LicenseKind::Loan(terms) = renewable.record.kind else {
        panic!("a loan");
    };
    let beyond = at(terms.max_end.as_datetime() + Duration::days(20));
    let renewed = service
        .service
        .admin_renew(renewable_id, Some(beyond), true)
        .await
        .unwrap();
    assert_eq!(renewed.status, Status::Ready);
    assert_eq!(renewed.state.record.rights.end, Some(beyond));
    assert!(matches!(
        service
            .service
            .admin_renew(
                renewable_id,
                Some(at(OffsetDateTime::now_utc() - Duration::days(1))),
                true
            )
            .await
            .unwrap_err(),
        AdminError::Invalid {
            field: "end",
            reason: REFUSED_END
        }
    ));
    let short = service.issue_loan(None).await;
    let current_end = short.record.rights.end.unwrap().as_datetime();
    assert!(matches!(
        service
            .service
            .admin_renew(
                short.record.id.as_str(),
                Some(at(current_end + Duration::minutes(30))),
                false
            )
            .await
            .unwrap_err(),
        AdminError::Invalid {
            field: "end",
            reason: REFUSED_END
        }
    ));
    assert!(matches!(
        service
            .service
            .admin_renew(renewable_id, None, false)
            .await
            .unwrap_err(),
        AdminError::Conflict {
            reason: ConflictReason::Status(LsdProblem::Renew)
        }
    ));

    let loan = service.issue_loan(None).await;
    let loan_id = loan.record.id.as_str();
    service
        .service
        .register(loan_id, Some("id=dev-1&name=Phone"))
        .await
        .unwrap();
    service
        .service
        .register(loan_id, Some("id=dev-2&name=Tablet"))
        .await
        .unwrap();
    let returned = service.service.admin_return(loan_id).await.unwrap();
    assert_eq!(returned.status, Status::Returned);
    assert!(matches!(
        service.service.admin_return(loan_id).await.unwrap_err(),
        AdminError::Conflict {
            reason: ConflictReason::Status(LsdProblem::ReturnAlready)
        }
    ));
    let status = service.service.license_status(loan_id).await.unwrap();
    assert_eq!(status.status.status, Status::Returned);
    assert_eq!(
        status.status.bytes,
        service
            .service
            .status_document(loan_id)
            .await
            .unwrap()
            .bytes
    );
    let devices: Vec<&str> = status.devices.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(devices, ["dev-1", "dev-2"]);

    let publication = service.add_epub(None).await;
    let purchase = service
        .service
        .issue_license(purchase_request(&publication.record.id, None, "user-2"))
        .await
        .unwrap();
    assert!(matches!(
        service
            .service
            .admin_return(purchase.record.id.as_str())
            .await
            .unwrap_err(),
        AdminError::Conflict {
            reason: ConflictReason::Status(LsdProblem::Return)
        }
    ));
}
