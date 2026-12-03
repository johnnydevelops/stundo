//! Writing messages: who the user may write to, recipient lists and search, sending
//! and replying (`/api/rest/view/v1|v2/messages/...`, bearer).
//!
//! Shapes: docs/TEACHER-API.md §9 (from the Untis Mobile app). Sending is multipart with
//! one JSON part named `request`; attachments are not supported here.

use reqwest::{StatusCode, multipart};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Result, Untis};

/// What the user may send (`messages/permissions`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MessagePermissions {
    /// Recipient kinds, e.g. `STUDENTS`, `PARENTS`, `STAFF`, `TEACHER`.
    pub options: Vec<String>,
    pub can_request_confirmation: bool,
    pub can_forbid_replies: bool,
}

/// A person who can receive a message.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Recipient {
    pub person_id: i64,
    pub user_id: i64,
    pub name: String,
    /// The class, for students.
    pub detail: String,
}

/// A ready-made set of recipients (e.g. a class).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RecipientGroup {
    pub title: String,
    pub subtitle: String,
    pub person_ids: Vec<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RecipientList {
    pub groups: Vec<RecipientGroup>,
    pub people: Vec<Recipient>,
}

/// A new message to `people` (of the recipient kind `option`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewMessage {
    pub option: String,
    pub people: Vec<Recipient>,
    pub subject: String,
    pub content: String,
    pub request_confirmation: bool,
    pub forbid_reply: bool,
}

/// Recipient kinds addressed by user id (`/messages/users`) rather than person id.
pub fn by_user_id(option: &str) -> bool {
    matches!(option, "STAFF" | "TEACHER" | "TEACHERS")
}

fn recipient(v: &Value) -> Recipient {
    let int = |k: &str| v.get(k).and_then(Value::as_i64).unwrap_or(0);
    let person = int("personId");
    Recipient {
        person_id: if person > 0 { person } else { int("id") },
        user_id: int("userId"),
        name: v.get("displayName").and_then(Value::as_str).unwrap_or_default().to_string(),
        detail: v.get("className").and_then(Value::as_str).unwrap_or_default().to_string(),
    }
}

/// `recipients/{option}`: groups from the sections, people from the person lists.
pub fn parse_recipients(v: &Value) -> RecipientList {
    let mut out = RecipientList::default();
    for sec in v.get("sections").and_then(Value::as_array).into_iter().flatten() {
        for g in sec.get("groups").and_then(Value::as_array).into_iter().flatten() {
            let s = |k: &str| g.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
            let ids: Vec<i64> = g
                .get("personIds")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_i64)
                .collect();
            if !ids.is_empty() {
                out.groups.push(RecipientGroup { title: s("title"), subtitle: s("subtitle"), person_ids: ids });
            }
        }
    }
    for block in v.get("persons").and_then(Value::as_array).into_iter().flatten() {
        for p in block.get("persons").and_then(Value::as_array).into_iter().flatten() {
            let r = recipient(p);
            if r.person_id > 0 && !out.people.iter().any(|x| x.person_id == r.person_id) {
                out.people.push(r);
            }
        }
    }
    out
}

impl NewMessage {
    /// The `request` part of the multipart body.
    pub fn request(&self) -> Value {
        let users = by_user_id(&self.option);
        let ids = |f: fn(&Recipient) -> i64| -> Vec<i64> { self.people.iter().map(f).filter(|x| *x > 0).collect() };
        json!({
            "recipientOption": self.option,
            "recipientPersonIds": if users { vec![] } else { ids(|r| r.person_id) },
            "recipientUserIds": if users { ids(|r| r.user_id) } else { vec![] },
            "recipientGroupIds": [],
            "subject": self.subject.trim(),
            "content": self.content.trim(),
            "requestConfirmation": self.request_confirmation,
            "forbidReply": self.forbid_reply,
            "copyToStudent": false,
            "attachmentIdsToDelete": [],
            "oneDriveAttachments": [],
        })
    }
}

impl Untis {
    pub(crate) async fn message_permissions_live(&mut self) -> Result<MessagePermissions> {
        let v: Value = self.get_bearer("/WebUntis/api/rest/view/v1/messages/permissions", &()).await?;
        Ok(MessagePermissions {
            options: v
                .get("recipientOptions")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect(),
            can_request_confirmation: v.get("allowRequestReadConfirmation").and_then(Value::as_bool).unwrap_or(false),
            can_forbid_replies: v.get("canForbidReplies").and_then(Value::as_bool).unwrap_or(false),
        })
    }

    pub(crate) async fn message_recipients_live(&mut self, option: &str) -> Result<RecipientList> {
        let v: Value = self
            .get_bearer(&format!("/WebUntis/api/rest/view/v1/messages/recipients/{option}"), &())
            .await?;
        Ok(parse_recipients(&v))
    }

    pub(crate) async fn search_recipients_live(&mut self, option: &str, text: &str) -> Result<Vec<Recipient>> {
        let v: Value = self
            .get_bearer(
                &format!("/WebUntis/api/rest/view/v1/messages/recipients/{option}/search"),
                &[("searchText", text.trim())],
            )
            .await?;
        Ok(v.get("users").and_then(Value::as_array).into_iter().flatten().map(recipient).collect())
    }

    /// Posts a multipart body with one JSON part `request` (bearer; one retry on 401).
    async fn post_request_part(&mut self, path: &str, request: &Value) -> Result<Value> {
        for attempt in 0..2 {
            let token = self.token(attempt > 0).await?;
            let part = multipart::Part::text(request.to_string())
                .mime_str("application/json")
                .map_err(|e| crate::Error::Unexpected(e.to_string()))?;
            let form = multipart::Form::new().part("request", part);
            let res = self.http().post(self.url_for(path)?).bearer_auth(token).multipart(form).send().await?;
            if res.status() == StatusCode::UNAUTHORIZED && attempt == 0 {
                continue;
            }
            if res.status() == StatusCode::NO_CONTENT {
                return Ok(Value::Null);
            }
            return Self::decode(path, res).await;
        }
        unreachable!()
    }

    pub(crate) async fn send_message_live(&mut self, m: &NewMessage) -> Result<()> {
        let path = if by_user_id(&m.option) {
            "/WebUntis/api/rest/view/v2/messages/users"
        } else {
            "/WebUntis/api/rest/view/v2/messages"
        };
        self.post_request_part(path, &m.request()).await.map(|_| ())
    }

    pub(crate) async fn reply_message_live(&mut self, id: i64, subject: &str, content: &str) -> Result<()> {
        self.post_request_part(
            &format!("/WebUntis/api/rest/view/v2/messages/{id}/reply"),
            &json!({ "subject": subject.trim(), "content": content.trim() }),
        )
        .await
        .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipients_and_request() {
        let list = parse_recipients(&json!({
            "sections": [{"sectionType": "CLASS", "groups": [
                {"groupId": 501, "title": "10b", "subtitle": "24", "personIds": [1, 2]},
                {"groupId": 502, "title": "leer", "personIds": []}
            ]}],
            "persons": [{"type": "OTHERS", "persons": [
                {"id": 9, "personId": 1, "userId": 77, "displayName": "Anna Berg", "className": "10b"}
            ]}]
        }));
        assert_eq!(list.groups.len(), 1, "empty groups are dropped");
        assert_eq!(list.people[0], Recipient { person_id: 1, user_id: 77, name: "Anna Berg".into(), detail: "10b".into() });
        let m = NewMessage { option: "STUDENTS".into(), people: list.people.clone(), subject: " Ausflug ".into(), ..Default::default() };
        let r = m.request();
        assert_eq!(r["recipientPersonIds"], json!([1]));
        assert_eq!(r["recipientUserIds"], json!([]));
        assert_eq!(r["subject"], "Ausflug");
        let t = NewMessage { option: "TEACHER".into(), people: list.people, ..Default::default() };
        assert_eq!(t.request()["recipientUserIds"], json!([77]));
    }
}
