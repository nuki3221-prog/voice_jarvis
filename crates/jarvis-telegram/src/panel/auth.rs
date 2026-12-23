// Every request carries initData: a string that Telegram signs with the bot token.
// https://core.telegram.org/bots/webapps#validating-data-received-via-the-mini-app

use hmac::{Hmac, Mac};
use serde::Deserialize;
use sha2::Sha256;

const MAX_AGE: i64 = 24 * 3600;

#[derive(Debug, PartialEq)]
pub enum Denied {
    // wrong signature or too old
    Signature,
    // signed by Telegram, but it is another person
    NotOwner,
}

#[derive(Deserialize)]
struct WebUser {
    id: i64,
}

pub fn check(token: &str, owner: i64, init_data: &str, now: i64) -> Result<(), Denied> {
    let mut fields: Vec<(String, String)> = form_urlencoded::parse(init_data.as_bytes()).into_owned().collect();
    let hash = fields.iter().position(|(k, _)| k == "hash")
        .map(|i| fields.remove(i).1)
        .and_then(|h| from_hex(&h))
        .ok_or(Denied::Signature)?;

    fields.sort();
    let text = fields.iter().map(|(k, v)| format!("{}={}", k, v)).collect::<Vec<_>>().join("\n");

    let secret = hmac(b"WebAppData", token.as_bytes()).finalize().into_bytes();
    hmac(&secret, text.as_bytes()).verify_slice(&hash).map_err(|_| Denied::Signature)?;

    let get = |name: &str| fields.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());

    let date: i64 = get("auth_date").and_then(|d| d.parse().ok()).ok_or(Denied::Signature)?;
    if now - date > MAX_AGE {
        return Err(Denied::Signature);
    }

    let user: WebUser = get("user").and_then(|u| serde_json::from_str(u).ok()).ok_or(Denied::Signature)?;
    if owner == 0 || user.id != owner {
        return Err(Denied::NotOwner);
    }
    Ok(())
}

fn hmac(key: &[u8], data: &[u8]) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("any key length is fine");
    mac.update(data);
    mac
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

#[cfg(test)]
pub fn sign(token: &str, user: i64, date: i64) -> String {
    let user = format!(r#"{{"id":{},"first_name":"Тони & Co"}}"#, user);
    let text = format!("auth_date={}\nquery_id=AAA\nuser={}", date, user);
    let secret = hmac(b"WebAppData", token.as_bytes()).finalize().into_bytes();
    let hash: String = hmac(&secret, text.as_bytes()).finalize().into_bytes()
        .iter().map(|b| format!("{:02x}", b)).collect();

    form_urlencoded::Serializer::new(String::new())
        .append_pair("query_id", "AAA")
        .append_pair("user", &user)
        .append_pair("auth_date", &date.to_string())
        .append_pair("hash", &hash)
        .finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_fresh_data_of_the_owner_is_accepted() {
        let good = sign("1:token", 42, 1000);
        assert_eq!(check("1:token", 42, &good, 1000), Ok(()));

        assert_eq!(check("1:other", 42, &good, 1000), Err(Denied::Signature));
        assert_eq!(check("1:token", 42, &good, 1000 + MAX_AGE + 1), Err(Denied::Signature));
        assert_eq!(check("1:token", 42, &good.replace("AAA", "AAB"), 1000), Err(Denied::Signature));
        assert_eq!(check("1:token", 42, "", 1000), Err(Denied::Signature));
        assert_eq!(check("1:token", 42, "hash=zz", 1000), Err(Denied::Signature));

        assert_eq!(check("1:token", 7, &good, 1000), Err(Denied::NotOwner));
        assert_eq!(check("1:token", 0, &sign("1:token", 0, 1000), 1000), Err(Denied::NotOwner));
    }

    // computed by Python's hmac, independently of the code above
    #[test]
    fn known_signature() {
        let data = "auth_date=1700000000&query_id=Q&user=%7B%22id%22%3A42%7D&hash=HASH";
        let hash = "2476fdc27db3db672b532f8583a0168b9c057f573c80ccc4ad28293b47d8ec1b";
        assert_eq!(check("123:ABC", 42, &data.replace("HASH", hash), 1700000000), Ok(()));
    }
}
