use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use quick_xml::{events::Event, Reader};
use rust_decimal::Decimal;

pub const ECB_HISTORY_URL: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-hist.xml";

pub type ReferenceRates = BTreeMap<NaiveDate, HashMap<String, Decimal>>;

pub fn parse_history(xml: &str) -> Option<ReferenceRates> {
    let mut reader = Reader::from_str(xml);
    let mut rates = ReferenceRates::new();
    let mut depth = 0_usize;
    let mut date = None;

    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) => {
                depth += 1;
                if tag.name().as_ref() == b"Cube" {
                    if let Some(time) = tag.try_get_attribute("time").ok()? {
                        let time = std::str::from_utf8(&time.value).ok()?;
                        date = Some((NaiveDate::parse_from_str(time, "%Y-%m-%d").ok()?, depth));
                    }
                }
            }
            Event::Empty(tag) if tag.name().as_ref() == b"Cube" => {
                if let Some((date, _)) = date {
                    let currency = tag.try_get_attribute("currency").ok()??;
                    let rate = tag.try_get_attribute("rate").ok()??;
                    let code = std::str::from_utf8(&currency.value).ok()?;
                    let value = std::str::from_utf8(&rate.value).ok()?;
                    let value = Decimal::from_str_exact(value).ok()?;
                    if value <= Decimal::ZERO {
                        return None;
                    }
                    rates.entry(date).or_default().insert(code.into(), value);
                }
            }
            Event::End(_) => {
                if date.is_some_and(|(_, start)| depth == start) {
                    date = None;
                }
                depth = depth.checked_sub(1)?;
            }
            Event::Eof => return (depth == 0 && !rates.is_empty()).then_some(rates),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ecb_reference_history_with_exact_rates() {
        let rates = parse_history(
            r#"<Cube>
                <Cube time='2025-01-03'><Cube currency='USD' rate='1.0312'/></Cube>
                <Cube time="2025-01-02">
                    <Cube currency="USD" rate="1.0321"/>
                    <Cube currency="CZK" rate="25.165"/>
                </Cube>
            </Cube>"#,
        )
        .unwrap();
        let friday = NaiveDate::from_ymd_opt(2025, 1, 3).unwrap();
        assert_eq!(rates[&friday]["USD"].to_string(), "1.0312");
        assert!(!rates[&friday].contains_key("CZK"));
        assert_eq!(
            rates[&friday.pred_opt().unwrap()]["CZK"].to_string(),
            "25.165"
        );
    }
}
