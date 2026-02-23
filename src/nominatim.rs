use snafu::ResultExt;

use crate::error::*;
use crate::geo::LatLon;

pub fn reverse_geocode(pos: LatLon) -> Result<String> {
    let url = format!(
        "https://nominatim.openstreetmap.org/reverse?format=json&lat={}&lon={}&zoom=8",
        pos.lat, pos.lon
    );

    let client = reqwest::blocking::Client::new();
    let response = client
        .get(&url)
        .header("User-Agent", "peak-bagger/0.1")
        .send()
        .context(ReverseGeocodeSnafu)?
        .text()
        .context(ReverseGeocodeSnafu)?;

    parse_location(&response)
}

fn parse_location(json: &str) -> Result<String> {
    let value =
        serde_json::from_str::<serde_json::Value>(json).context(ParseGeocodeResponseSnafu)?;

    let address = &value["address"];

    let county = address["county"]
        .as_str()
        .or_else(|| address["city"].as_str())
        .or_else(|| address["town"].as_str())
        .unwrap_or("Unknown");

    let state = address["state"].as_str().unwrap_or("Unknown");

    Ok(format!("{county}, {state}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_nominatim_response() {
        let json = r#"{
      "address": {
        "county": "King County",
        "state": "Washington",
        "country": "United States"
      }
    }"#;

        let location = parse_location(json).unwrap();
        assert_eq!(location, "King County, Washington");
    }

    #[test]
    fn parse_response_with_city() {
        let json = r#"{
      "address": {
        "city": "Seattle",
        "state": "Washington",
        "country": "United States"
      }
    }"#;

        let location = parse_location(json).unwrap();
        assert_eq!(location, "Seattle, Washington");
    }

    #[test]
    fn parse_response_missing_fields() {
        let json = r#"{"address": {}}"#;
        let location = parse_location(json).unwrap();
        assert_eq!(location, "Unknown, Unknown");
    }
}
