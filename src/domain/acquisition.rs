use super::valid_text;

// ISO 4217 List One (SIX, 2026-09-17), codes with numeric minor units.
// Keep historical codes readable when updating; see DATA_MODEL.md.
const CURRENCIES: &str = "
    AED AFN ALL AMD AOA ARS AUD AWG AZN BAM BBD BDT BHD BIF BMD BND BOB BOV BRL BSD
    BTN BWP BYN BZD CAD CDF CHE CHF CHW CLF CLP CNY COP COU CRC CUP CVE CZK DJF DKK
    DOP DZD EGP ERN ETB EUR FJD FKP GBP GEL GHS GIP GMD GNF GTQ GYD HKD HNL HTG HUF
    IDR ILS INR IQD IRR ISK JMD JOD JPY KES KGS KHR KMF KPW KRW KWD KYD KZT LAK LBP
    LKR LRD LSL LYD MAD MDL MGA MKD MMK MNT MOP MRU MUR MVR MWK MXN MXV MYR MZN NAD
    NGN NIO NOK NPR NZD OMR PAB PEN PGK PHP PKR PLN PYG QAR RON RSD RUB RWF SAR SBD
    SCR SDG SEK SGD SHP SLE SOS SRD SSP STN SVC SYP SZL THB TJS TMT TND TOP TRY TTD
    TWD TZS UAH UGX USD USN UYI UYU UYW UZS VED VES VND VUV WST XAD XAF XCD XCG XOF
    XPF YER ZAR ZMW ZWG";

/// Acquisition cost. The amount and currency are present or absent together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Price {
    /// Nonnegative amount in the currency's minor units, without conversion.
    pub minor: i64,
    /// Uppercase three-letter ISO 4217 code.
    pub currency: String,
}

impl Price {
    pub(super) fn validate(&self) -> Result<(), &'static str> {
        if self.minor < 0 {
            return Err("cost_minor");
        }
        if !Acquisition::currencies().any(|code| code == self.currency) {
            return Err("currency");
        }
        Ok(())
    }
}

/// Bottle-specific purchase and current storage information.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Acquisition {
    /// Gregorian calendar date in YYYY-MM-DD form, independent of time zone.
    pub purchase_date: Option<String>,
    /// Unknown cost is distinct from zero.
    pub cost: Option<Price>,
    /// Current shelf or other location (up to 512 UTF-8 bytes).
    pub location: Option<String>,
}

impl Acquisition {
    pub(crate) fn currencies() -> impl Iterator<Item = &'static str> {
        CURRENCIES.split_ascii_whitespace()
    }

    /// Validate before saving. Errors name a field, never its contents.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self
            .purchase_date
            .as_deref()
            .is_some_and(|date| !valid_date(date))
        {
            return Err("purchase_date");
        }
        if let Some(cost) = &self.cost {
            cost.validate()?;
        }
        if self
            .location
            .as_deref()
            .is_some_and(|v| !valid_text(v, 512))
        {
            return Err("location");
        }
        Ok(())
    }
}

pub(crate) fn valid_date(date: &str) -> bool {
    if date.len() != 10
        || !date.is_ascii()
        || date.as_bytes()[4] != b'-'
        || date.as_bytes()[7] != b'-'
    {
        return false;
    }
    let number = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse::<u16>().ok())
            .flatten()
    };
    let (Some(year), Some(month), Some(day)) =
        (number(&date[..4]), number(&date[5..7]), number(&date[8..]))
    else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => return false,
    };
    year > 0 && (1..=days).contains(&day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn purchase_dates_are_real_calendar_days() {
        let mut draft = Acquisition::default();
        for date in ["0001-01-01", "2000-02-29", "2024-02-29", "9999-12-31"] {
            draft.purchase_date = Some(date.into());
            assert_eq!(draft.validate(), Ok(()));
        }
        for date in [
            "",
            "0000-01-01",
            "1900-02-29",
            "2024-02-30",
            "2024-04-31",
            "2024-13-01",
            "2024-00-01",
            "2024-01-00",
            "2024/03/01",
            "2024-1-01",
            "2024-01-+1",
            "202é01-01",
        ] {
            draft.purchase_date = Some(date.into());
            assert_eq!(draft.validate(), Err("purchase_date"), "{date}");
        }
    }

    #[test]
    fn price_is_nonnegative_in_a_recognized_currency() {
        let price = |minor, code: &str| Acquisition {
            cost: Some(Price {
                minor,
                currency: code.into(),
            }),
            ..Default::default()
        };
        assert_eq!(Acquisition::default().validate(), Ok(()));
        for code in ["USD", "JPY", "EUR", "KWD", "CLF", "XCG"] {
            assert_eq!(price(0, code).validate(), Ok(()));
            assert_eq!(price(i64::MAX, code).validate(), Ok(()));
        }
        assert_eq!(price(-1, "USD").validate(), Err("cost_minor"));
        for code in ["", "usd", "ZZZ", "XXX", "XTS", "XAU", " USD", "USD EUR"] {
            assert_eq!(price(1, code).validate(), Err("currency"));
        }
    }

    #[test]
    fn shelf_is_bounded_in_bytes() {
        for location in ["\t".into(), "a\0b".into(), "é".repeat(257)] {
            let draft = Acquisition {
                location: Some(location),
                ..Default::default()
            };
            assert_eq!(draft.validate(), Err("location"));
        }
    }
}
