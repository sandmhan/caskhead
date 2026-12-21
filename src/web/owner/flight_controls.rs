//! Host-only anonymous scoring controls; authorization is the caller's responsibility.

use crate::{
    application::flights::SavedFlight,
    domain::{BlindSheet, FlightId},
};
use std::fmt::Write;

pub(super) fn render(id: FlightId, flight: &SavedFlight, csrf: &str) -> String {
    render_sheet(
        id,
        flight.blind_sheet(),
        flight.revision(),
        flight.revealed(),
        csrf,
    )
}

fn escape_attribute(value: &str) -> String {
    let mut escaped = String::new();
    for c in value.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(c),
        }
    }
    escaped
}

fn render_sheet(
    id: FlightId,
    sheet: &BlindSheet,
    revision: i64,
    revealed: bool,
    csrf: &str,
) -> String {
    let mut html = String::from("<h2>Anonymous scores</h2><ol role=\"list\">");
    for (index, score) in sheet.scores().iter().enumerate() {
        let score = score.map_or_else(|| "Not scored".to_owned(), |rating| rating.to_string());
        let _ = write!(html, "<li>Slot {}: {score}</li>", index + 1);
    }
    html.push_str("</ol>");
    if revealed {
        html.push_str(
            "<p>Scoring is permanently closed because this flight has been revealed.</p>",
        );
        return html;
    }

    let flight = format!("{:032x}", u128::from_be_bytes(id.0));
    html.push_str("<p>Choose a slot and enter a rating from 0 to 10, with at most one decimal place. You can clear a score. Reveal permanently closes scoring, including any unscored slots.</p>");
    // Outside a dialog, implicit Enter submission cannot navigate or send a request.
    let _ = write!(
        html,
        r#"<form id="scoring" method="dialog" data-csrf="{}" data-flight="{flight}" data-revision="{revision}">"#,
        escape_attribute(csrf)
    );
    html.push_str(
        r#"<div class="fields"><div><label for="flight-slot">Slot</label><select id="flight-slot" name="slot">"#,
    );
    for slot in 1..=sheet.scores().len() {
        let _ = write!(html, "<option value=\"{slot}\">Slot {slot}</option>");
    }
    html.push_str(r#"</select></div><div><label for="flight-rating">Rating (0 to 10)</label><input id="flight-rating" name="rating" type="text" inputmode="decimal"></div></div>
<div class="flight-host-actions"><button type="button" id="score">Review score</button><button type="button" id="clear">Review clearing a score</button></div>
<div class="flight-reveal-action"><button type="button" id="reveal">Review reveal</button></div></form>"#);
    html.push_str("<section id=\"flight-review\" hidden><h2 tabindex=\"-1\">Review action</h2><p id=\"flight-summary\"></p><div class=\"review-actions\"><button type=\"button\" id=\"flight-edit\">Edit</button><button type=\"button\" id=\"flight-confirm\" aria-describedby=\"flight-summary\">Confirm</button></div></section><p id=\"flight-problem\" role=\"alert\" tabindex=\"-1\"></p><p id=\"flight-progress\" role=\"status\"></p>");
    let _ = write!(
        html,
        r#"<a id="flight-reload" hidden href="/owner/flights/{flight}">Reload flight</a><script type="module" src="/owner/flight-actions.js"></script>"#
    );
    html
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{BlindSheet, FlightId, Rating};

    fn sheet() -> BlindSheet {
        let mut sheet = BlindSheet::new(3).unwrap();
        assert!(sheet.set_score(1, Some(Rating::from_tenths(0).unwrap())));
        assert!(sheet.set_score(3, Some(Rating::from_tenths(75).unwrap())));
        sheet
    }

    #[test]
    fn open_flight_shows_ordered_anonymous_scores_and_accessible_controls() {
        let html = render_sheet(FlightId([0xab; 16]), &sheet(), 42, false, "token\"<&'");
        let zero = html.find("Slot 1: 0.0").unwrap();
        let missing = html.find("Slot 2: Not scored").unwrap();
        let scored = html.find("Slot 3: 7.5").unwrap();
        assert!(zero < missing && missing < scored);
        for fragment in [
            "<ol",
            "<form id=\"scoring\" method=\"dialog\"",
            "data-csrf=\"token&quot;&lt;&amp;&#39;\"",
            "data-flight=\"abababababababababababababababab\"",
            "data-revision=\"42\"",
            "name=\"slot\"",
            "value=\"1\"",
            "value=\"3\"",
            "name=\"rating\"",
            "id=\"score\"",
            "id=\"clear\"",
            "id=\"reveal\"",
            "id=\"flight-review\" hidden",
            "<h2 tabindex=\"-1\"",
            "id=\"flight-edit\"",
            "id=\"flight-confirm\"",
            "id=\"flight-problem\" role=\"alert\" tabindex=\"-1\"",
            "id=\"flight-progress\" role=\"status\"",
            "id=\"flight-reload\" hidden href=\"/owner/flights/abababababababababababababababab\"",
            "type=\"module\" src=\"/owner/flight-actions.js\"",
        ] {
            assert!(html.contains(fragment), "missing {fragment}");
        }
        assert_eq!(html.matches("type=\"button\"").count(), 5);
        assert!(!html.contains("type=\"submit\""));
        assert!(!html.contains("value=\"4\""));
    }

    #[test]
    fn revealed_flight_is_permanently_closed_without_tokens_or_controls() {
        let html = render_sheet(FlightId([1; 16]), &sheet(), 9, true, "secret-token");
        assert!(html.contains("Slot 1: 0.0"));
        assert!(html.contains("Slot 2: Not scored"));
        assert!(html.contains("permanently closed"));
        for forbidden in [
            "secret-token",
            "<form",
            "<button",
            "<script",
            "data-csrf",
            "data-revision",
            "flight-reload",
        ] {
            assert!(!html.contains(forbidden), "unexpected {forbidden}");
        }
    }
}
