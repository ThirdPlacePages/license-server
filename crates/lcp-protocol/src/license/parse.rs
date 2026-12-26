use super::{ContentKey, Encryption, LicenseDocument, Rights, Signature, User, UserKey};
use crate::extract::{Checker, Presence};
use crate::json::{self, JsonPointer, JsonType, Limits, Object, Value};
use crate::link::{Link, LinkRules, read_links};
use crate::violation::{ProtocolError, Violation, ViolationKind, Violations};

const LICENSE_LINK_RULES: LinkRules = LinkRules {
    element: "LCP-3.5-1",
    href: "LCP-3.5-2",
    rel: "LCP-3.5-3",
    title: "LCP-3.5-4",
    media_type: "LCP-3.5-5",
    templated: "LCP-3.5-6",
    profile: "LCP-3.5-7",
    duplicate: "LCP-schema-4",
};

/// A relation every License Document links to.
struct RequiredLink {
    rel: &'static str,
    /// The requirement that a link has the relation.
    missing: &'static str,
    /// The requirement of the schema that one such link has a URI as its `href`.
    templated: &'static str,
}

const REQUIRED_LINKS: [RequiredLink; 2] = [
    RequiredLink {
        rel: "hint",
        missing: "LCP-3.5-11",
        templated: "LCP-schema-8",
    },
    RequiredLink {
        rel: "publication",
        missing: "LCP-3.5-12",
        templated: "LCP-schema-9",
    },
];

/// Reads a License Document (LCP §3). Its signature is not verified.
///
/// The input is parsed as [`json::parse`] does, within `limits`. A refused document gives all the
/// errors found; a document that is kept records its warnings.
pub fn parse_license(input: &[u8], limits: Limits) -> Result<LicenseDocument, ProtocolError> {
    match json::parse(input, limits)? {
        Value::Object(json) => read_license(json),
        _ => {
            let mut errors = Violations::default();
            errors.push(Violation {
                path: JsonPointer::root(),
                kind: ViolationKind::WrongType {
                    expected: JsonType::Object,
                },
                requirement: "LCP-schema-1",
            });
            Err(ProtocolError::Invalid(errors))
        }
    }
}

/// Reads the members of a License Document from its tree.
pub(crate) fn read_license(json: Object) -> Result<LicenseDocument, ProtocolError> {
    let mut checker = Checker::new();
    let root = JsonPointer::root();

    let id = checker.string(&json, &root, "id", Presence::Required, "LCP-3.3-1");
    let issued = checker.datetime(
        &json,
        &root,
        "issued",
        Presence::Required,
        "LCP-3.3-2",
        "LCP-schema-2",
    );
    let provider = checker.uri(&json, &root, "provider", "LCP-3.3-3");
    let updated = checker.datetime(
        &json,
        &root,
        "updated",
        Presence::Optional,
        "LCP-3.3-4",
        "LCP-schema-2",
    );
    let encryption = checker
        .object(&json, &root, "encryption", Presence::Required, "LCP-3.4-1")
        .and_then(|encryption| {
            read_encryption(&mut checker, encryption, &root.member("encryption"))
        });
    // A missing `links` breaks the specification, another type the schema.
    let requirement = if json.get("links").is_some() {
        "LCP-schema-3"
    } else {
        "LCP-3.5-1"
    };
    let links = checker
        .array(&json, &root, "links", Presence::Required, requirement)
        .map(|links| read_license_links(&mut checker, links, &root.member("links")));
    let rights = checker
        .object(&json, &root, "rights", Presence::Optional, "LCP-3.6-1")
        .map(|rights| read_rights(&mut checker, rights, &root.member("rights")));
    let user = checker
        .object(&json, &root, "user", Presence::Optional, "LCP-3.7-1")
        .map(|user| read_user(&mut checker, user, &root.member("user")));
    let signature = checker
        .object(&json, &root, "signature", Presence::Required, "LCP-3.8-1")
        .and_then(|signature| read_signature(&mut checker, signature, &root.member("signature")));

    let (Some(id), Some(issued), Some(provider), Some(encryption), Some(links), Some(signature)) =
        (id, issued, provider, encryption, links, signature)
    else {
        // Each of these is `None` only once an error is recorded, so `finish` fails.
        return checker
            .finish()
            .and(Err(ProtocolError::Invalid(Violations::default())));
    };
    let warnings = checker.finish()?;

    Ok(LicenseDocument {
        id: id.to_owned(),
        issued,
        updated,
        provider: provider.to_owned(),
        encryption,
        links,
        rights,
        user,
        signature,
        warnings,
        json,
    })
}

fn read_encryption(
    checker: &mut Checker,
    encryption: &Object,
    at: &JsonPointer,
) -> Option<Encryption> {
    let profile = checker.uri(encryption, at, "profile", "LCP-3.4-2");
    let content_key = checker
        .object(
            encryption,
            at,
            "content_key",
            Presence::Required,
            "LCP-3.4-3",
        )
        .and_then(|key| read_content_key(checker, key, &at.member("content_key")));
    let user_key = checker
        .object(encryption, at, "user_key", Presence::Required, "LCP-3.4-4")
        .and_then(|key| read_user_key(checker, key, &at.member("user_key")));
    Some(Encryption {
        profile: profile?.to_owned(),
        content_key: content_key?,
        user_key: user_key?,
    })
}

fn read_content_key(checker: &mut Checker, key: &Object, at: &JsonPointer) -> Option<ContentKey> {
    let encrypted_value = checker.base64(key, at, "encrypted_value", "LCP-3.4-5");
    let algorithm = checker.uri(key, at, "algorithm", "LCP-3.4-6");
    Some(ContentKey {
        encrypted_value: encrypted_value?,
        algorithm: algorithm?.to_owned(),
    })
}

fn read_user_key(checker: &mut Checker, key: &Object, at: &JsonPointer) -> Option<UserKey> {
    let text_hint = checker.string(key, at, "text_hint", Presence::Required, "LCP-3.4-8");
    let algorithm = checker.uri(key, at, "algorithm", "LCP-3.4-9");
    let key_check = checker.base64(key, at, "key_check", "LCP-3.4-11");
    let members = ["text_hint", "algorithm", "key_check"];
    checker.extra_members(key, at, &members, "LCP-schema-5");
    Some(UserKey {
        text_hint: text_hint?.to_owned(),
        algorithm: algorithm?.to_owned(),
        key_check: key_check?,
    })
}

fn read_license_links(checker: &mut Checker, values: &[Value], at: &JsonPointer) -> Vec<Link> {
    let links = read_links(checker, values, at, &LICENSE_LINK_RULES);
    for required in &REQUIRED_LINKS {
        let rel = required.rel;
        // The values are searched, as a link refused for another member is not missing.
        if !values.iter().any(|link| has_rel(link, rel)) {
            let kind = ViolationKind::MissingLink { rel };
            checker.error(at.clone(), kind, required.missing);
        }
        let mut with_rel = links.iter().filter(|link| link.has_rel(rel)).peekable();
        if with_rel.peek().is_some() && with_rel.all(Link::templated) {
            checker.warn(at.clone(), ViolationKind::TemplatedLink, required.templated);
        }
    }
    links
}

fn has_rel(link: &Value, rel: &str) -> bool {
    match link.as_object().and_then(|link| link.get("rel")) {
        Some(Value::String(own)) => own == rel,
        Some(Value::Array(own)) => own.iter().any(|own| own.as_str() == Some(rel)),
        _ => false,
    }
}

fn read_rights(checker: &mut Checker, rights: &Object, at: &JsonPointer) -> Rights {
    let print = checker.right(rights, at, "print", "LCP-3.6-2");
    let copy = checker.right(rights, at, "copy", "LCP-3.6-3");
    let mut date = |name, requirement| {
        checker.datetime(
            rights,
            at,
            name,
            Presence::Optional,
            requirement,
            "LCP-schema-2",
        )
    };
    Rights {
        print,
        copy,
        start: date("start", "LCP-3.6-4"),
        end: date("end", "LCP-3.6-5"),
    }
}

fn read_user(checker: &mut Checker, user: &Object, at: &JsonPointer) -> User {
    let mut field = |name, requirement| {
        checker
            .string(user, at, name, Presence::Optional, requirement)
            .map(str::to_owned)
    };
    let id = field("id", "LCP-3.7-2");
    let email = field("email", "LCP-3.7-3");
    let name = field("name", "LCP-3.7-4");
    let encrypted = checker
        .array(user, at, "encrypted", Presence::Optional, "LCP-3.7-5")
        .map(|fields| read_encrypted(checker, fields, &at.member("encrypted")))
        .unwrap_or_default();
    User {
        id,
        email,
        name,
        encrypted,
    }
}

fn read_encrypted(checker: &mut Checker, fields: &[Value], at: &JsonPointer) -> Vec<String> {
    let mut names = Vec::new();
    for (index, field) in fields.iter().enumerate() {
        if let Some(name) = field.as_str() {
            names.push(name.to_owned());
        } else {
            let kind = ViolationKind::WrongType {
                expected: JsonType::String,
            };
            checker.error(at.index(index), kind, "LCP-3.7-5");
        }
    }
    names
}

fn read_signature(
    checker: &mut Checker,
    signature: &Object,
    at: &JsonPointer,
) -> Option<Signature> {
    let algorithm = checker.uri(signature, at, "algorithm", "LCP-3.8-2");
    let certificate = checker.base64(signature, at, "certificate", "LCP-3.8-4");
    let value = checker.base64(signature, at, "value", "LCP-3.8-5");
    let members = ["algorithm", "certificate", "value"];
    checker.extra_members(signature, at, &members, "LCP-schema-6");
    Some(Signature {
        algorithm: algorithm?.to_owned(),
        certificate: certificate?,
        value: value?,
    })
}
