//! Website visitors from Plausible, and sales from Stripe, with the user's own keys.

use std::io;

use serde_json::Value;

use crate::{
    editor::Editor,
    net::{escape, Topic},
    panel::{self, button, label, Action, Area, Item, Look, WIDTH},
    secret,
    settings::Choice,
};

const FRESH: u64 = 5 * 60_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Service {
    Plausible,
    Stripe,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Range {
    Today,
    Week,
    Month,
}

impl Choice for Range {
    const ALL: &'static [(Self, &'static str, &'static str)] =
        &[(Self::Today, "day", "Today"), (Self::Week, "7d", "7 days"), (Self::Month, "30d", "30 days")];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Range,
    Refresh,
    /// Deletes the key.
    Disconnect,
}

pub struct Download {
    pub topic: Topic,
    pub url: String,
    pub key: String,
}

pub struct Account {
    service: Service,
    /// Site and key for Plausible, only the key for Stripe.
    login: Option<Vec<String>>,
    /// The first half of a login being typed.
    site: Option<String>,
    pub editor: Editor,
    range: Range,
    fetched: Option<u64>,
    /// Large number, what it is, and smaller lines below.
    report: Option<(String, Vec<(String, String)>)>,
    note: &'static str,
    /// Stripe answers in pages.
    sales: Sales,
}

#[derive(Default)]
struct Sales {
    /// Lowest unit totals by currency: gross, refunds, fees.
    totals: std::collections::BTreeMap<String, [i64; 3]>,
    count: u64,
    pages: u32,
    partial: bool,
}

impl Account {
    pub fn load(service: Service) -> Self {
        let login = secret::load(file(service)).map(|text| text.lines().map(str::to_owned).collect::<Vec<_>>());
        let login = login.filter(|login| login.len() == if service == Service::Plausible { 2 } else { 1 });
        Self {
            service,
            login,
            site: None,
            editor: Editor::default(),
            range: Range::Today,
            fetched: None,
            report: None,
            note: "Loading",
            sales: Sales::default(),
        }
    }

    pub fn needs_login(&self) -> bool {
        self.login.is_none()
    }

    /// Enter was pressed in the field.
    pub fn submit(&mut self) -> io::Result<()> {
        let text = self.editor.text().trim().to_owned();
        if text.is_empty() || text.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Ok(());
        }
        self.editor.clear();
        let login = match (self.service, self.site.take()) {
            (Service::Plausible, None) => {
                self.site = Some(text);
                return Ok(());
            }
            (Service::Plausible, Some(site)) => vec![site, text],
            (Service::Stripe, _) => vec![text],
        };
        secret::save(file(self.service), &login.join("\n"))?;
        (self.login, self.fetched, self.note) = (Some(login), None, "Loading");
        Ok(())
    }

    pub fn act(&mut self, act: Act) -> io::Result<()> {
        (self.fetched, self.report, self.note) = (None, None, "Loading");
        match act {
            Act::Range => self.range = self.range.next(),
            Act::Refresh => {}
            Act::Disconnect => {
                self.login = None;
                return crate::store::remove(file(self.service));
            }
        }
        Ok(())
    }

    /// The download to make when there is no recent report. `midnight` is in seconds since 1970.
    pub fn refresh(&mut self, now: u64, midnight: i64) -> Option<Download> {
        let login = self.login.as_ref()?;
        if self.fetched.is_some_and(|fetched| now - fetched < FRESH) {
            return None;
        }
        self.fetched = Some(now);
        let key = login.last()?.clone();
        let url = match self.service {
            Service::Plausible => format!(
                "https://plausible.io/api/v1/stats/aggregate?site_id={}&period={}\
                 &metrics=visitors,pageviews,bounce_rate,visit_duration&compare=previous_period",
                escape(&login[0]),
                self.range.saved()
            ),
            Service::Stripe => {
                self.sales = Sales::default();
                stripe_page(self.since(midnight), None)
            }
        };
        Some(Download { topic: Topic::Business(self.service, self.range), url, key })
    }

    fn since(&self, midnight: i64) -> i64 {
        let days = match self.range {
            Range::Today => 0,
            Range::Week => 6,
            Range::Month => 29,
        };
        midnight - days * 86_400
    }

    /// Returns the next page to get, if there is one.
    pub fn received(&mut self, range: Range, text: Option<&str>, midnight: i64) -> Option<Download> {
        // The user has moved on to another range.
        if range != self.range {
            return None;
        }
        let key = self.login.as_ref()?.last()?.clone();
        let answer = text.and_then(|text| serde_json::from_str::<Value>(text).ok());
        let Some(answer) = answer else {
            (self.fetched, self.report, self.note) = (None, None, "No answer. Check the key and the connection");
            return None;
        };
        match self.service {
            Service::Plausible => self.report = visitors(&answer),
            Service::Stripe => {
                if let Some(after) = self.sales.add(&answer) {
                    let url = stripe_page(self.since(midnight), Some(&after));
                    return Some(Download { topic: Topic::Business(self.service, range), url, key });
                }
                self.report = Some(self.sales.report());
            }
        }
        if self.report.is_none() {
            self.note = "The answer could not be read";
        }
        None
    }

    pub fn items(&self, typing: bool) -> Vec<Item> {
        let act = match self.service {
            Service::Plausible => Action::Visitors as fn(Act) -> Action,
            Service::Stripe => Action::Revenue,
        };
        if self.login.is_none() {
            let (hint, help) = match (self.service, &self.site) {
                (Service::Plausible, None) => ("Your site, such as example.com", "Visitors come from plausible.io"),
                (Service::Plausible, Some(_)) => ("Stats API key", "In Plausible: Settings, API keys"),
                (Service::Stripe, _) => {
                    ("Restricted key", "In Stripe: a restricted key that can only read balance transactions")
                }
            };
            return vec![
                panel::field(92.0, 124.0, &self.editor, typing, hint),
                label(136.0, 24.0, Look::Small, help),
                label(158.0, 24.0, Look::Small, "Press Enter. The key is kept encrypted on this PC"),
            ];
        }
        let bottom = |left: f32, right: f32| -> Area { (left, 196.0, right, 226.0) };
        let mut items = vec![
            button(bottom(16.0, 116.0), Look::Button, self.range.label(), act(Act::Range)),
            button(bottom(122.0, 222.0), Look::Button, "Refresh", act(Act::Refresh)),
            button(bottom(WIDTH - 126.0, WIDTH - 16.0), Look::Button, "Disconnect", act(Act::Disconnect)),
        ];
        let Some((headline, lines)) = &self.report else {
            items.push(label(100.0, 40.0, Look::Muted, self.note));
            return items;
        };
        items.push(label(46.0, 46.0, Look::Heading, headline));
        for (index, (name, value)) in lines.iter().take(4).enumerate() {
            let left = 16.0 + (index % 2) as f32 * 207.0;
            let top = 98.0 + (index / 2) as f32 * 40.0;
            let area = (left, top, left + 201.0, top + 34.0);
            items.push(Item { area, look: Look::Line, text: name.clone(), action: None });
            items.push(Item { area, look: Look::Value, text: value.clone(), action: None });
        }
        items
    }
}

fn file(service: Service) -> &'static str {
    match service {
        Service::Plausible => "plausible.key",
        Service::Stripe => "stripe.key",
    }
}

fn visitors(answer: &Value) -> Option<(String, Vec<(String, String)>)> {
    let results = &answer["results"];
    let value = |name: &str| results[name]["value"].as_f64();
    let change = results["visitors"]["change"].as_f64();
    let seconds = value("visit_duration").unwrap_or(0.0) as u64;
    Some((
        format!("{} visitors", value("visitors")?),
        vec![
            ("Page views".into(), value("pageviews").unwrap_or(0.0).to_string()),
            ("Change".into(), change.map_or("-".into(), |change| format!("{change:+.0}%"))),
            ("Left at once".into(), format!("{:.0}%", value("bounce_rate").unwrap_or(0.0))),
            ("Visit".into(), format!("{}:{:02}", seconds / 60, seconds % 60)),
        ],
    ))
}

fn stripe_page(since: i64, after: Option<&str>) -> String {
    let mut url = format!("https://api.stripe.com/v1/balance_transactions?limit=100&created%5Bgte%5D={since}");
    if let Some(after) = after {
        url += &format!("&starting_after={}", escape(after));
    }
    url
}

impl Sales {
    /// Returns where the next page starts.
    fn add(&mut self, page: &Value) -> Option<String> {
        const MOST_PAGES: u32 = 20;
        let entries = page["data"].as_array()?;
        for entry in entries {
            let amount = entry["amount"].as_i64().unwrap_or(0);
            let totals = self.totals.entry(entry["currency"].as_str().unwrap_or_default().to_uppercase()).or_default();
            match entry["type"].as_str().unwrap_or_default() {
                "charge" | "payment" => {
                    totals[0] += amount;
                    self.count += 1;
                }
                "refund" | "payment_refund" => totals[1] -= amount,
                // Payouts and transfers move money that was already counted.
                _ => continue,
            }
            totals[2] += entry["fee"].as_i64().unwrap_or(0);
        }
        self.pages += 1;
        let more = page["has_more"].as_bool().unwrap_or(false);
        self.partial = more && self.pages >= MOST_PAGES;
        entries.last().filter(|_| more && !self.partial)?["id"].as_str().map(str::to_owned)
    }

    fn report(&self) -> (String, Vec<(String, String)>) {
        let main = self.totals.iter().max_by_key(|(_, totals)| totals[0]).filter(|(_, totals)| **totals != [0; 3]);
        let Some((currency, [gross, refunds, fees])) = main else {
            return ("No sales".into(), Vec::new());
        };
        let others = self.totals.values().filter(|totals| **totals != [0; 3]).count() - 1;
        let more = if self.partial { " or more" } else { "" };
        let mut lines = vec![
            ("Sales".into(), format!("{}{more}", self.count)),
            ("Fees".into(), money(*fees, currency)),
            ("Refunds".into(), money(*refunds, currency)),
            ("After both".into(), money(gross - refunds - fees, currency)),
        ];
        if others > 0 {
            lines[0].0 = format!("Sales, +{others} currencies");
        }
        (money(*gross, currency), lines)
    }
}

/// Stripe counts in the smallest unit, which is the whole unit for some currencies.
fn money(amount: i64, currency: &str) -> String {
    const WHOLE: [&str; 15] =
        ["BIF", "CLP", "DJF", "GNF", "JPY", "KMF", "KRW", "MGA", "PYG", "RWF", "VND", "VUV", "XAF", "XOF", "XPF"];
    const THOUSANDTHS: [&str; 5] = ["BHD", "JOD", "KWD", "OMR", "TND"];
    if WHOLE.contains(&currency) {
        format!("{amount} {currency}")
    } else if THOUSANDTHS.contains(&currency) {
        format!("{:.3} {currency}", amount as f64 / 1000.0)
    } else {
        format!("{:.2} {currency}", amount as f64 / 100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_up_sales_over_pages() {
        let mut sales = Sales::default();
        let first = serde_json::json!({"has_more": true, "data": [
            {"id": "a", "type": "charge", "amount": 1000, "fee": 59, "currency": "usd"},
            {"id": "b", "type": "payout", "amount": -5000, "fee": 0, "currency": "usd"},
        ]});
        let last = serde_json::json!({"has_more": false, "data": [
            {"id": "c", "type": "refund", "amount": -250, "fee": 0, "currency": "usd"},
            {"id": "d", "type": "charge", "amount": 500, "fee": 0, "currency": "jpy"},
        ]});
        assert_eq!(sales.add(&first).as_deref(), Some("b"));
        assert_eq!(sales.add(&last), None);
        let (headline, lines) = sales.report();
        assert_eq!(headline, "10.00 USD");
        assert_eq!(lines[3].1, "6.91 USD");
        assert_eq!((money(500, "JPY"), money(1500, "KWD")), ("500 JPY".into(), "1.500 KWD".into()));
        assert_eq!(Sales::default().report().0, "No sales");
    }

    #[test]
    fn reads_visitors() {
        let answer = serde_json::json!({"results": {"visitors": {"value": 12, "change": -5}, "pageviews": {"value": 30},
            "bounce_rate": {"value": 40}, "visit_duration": {"value": 65}}});
        let (headline, lines) = visitors(&answer).unwrap();
        assert_eq!((headline.as_str(), lines[1].1.as_str(), lines[3].1.as_str()), ("12 visitors", "-5%", "1:05"));
        assert_eq!(visitors(&serde_json::json!({"error": "no"})), None);
    }
}
