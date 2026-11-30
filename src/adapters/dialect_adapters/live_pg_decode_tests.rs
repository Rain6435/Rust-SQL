//! Unit tests for PostgreSQL binary value decoding.

#[cfg(test)]
mod tests {
    use super::super::live_pg_decode::*;
    use tokio_postgres::types::{FromSql, Type};

    fn numeric(ndigits: u16, weight: i16, sign: u16, dscale: u16, digits: &[u16]) -> String {
        let mut raw = Vec::new();
        for w in [ndigits, weight as u16, sign, dscale].iter().chain(digits) {
            raw.extend_from_slice(&w.to_be_bytes());
        }
        PgNumeric::from_sql(&Type::NUMERIC, &raw).unwrap().0
    }

    #[test]
    fn decodes_numeric_binary_exactly() {
        assert_eq!(numeric(2, 0, 0, 2, &[123, 4500]), "123.45");
        assert_eq!(numeric(1, -1, 0, 4, &[12]), "0.0012");
        assert_eq!(numeric(1, 1, 0, 0, &[1]), "10000");
        assert_eq!(numeric(1, -2, 0x4000, 5, &[1000]), "-0.00001");
        assert_eq!(numeric(0, 0, 0, 0, &[]), "0");
        assert_eq!(numeric(0, 0, 0xC000, 0, &[]), "NaN");
        assert_eq!(numeric(3, 2, 0, 1, &[12, 3456, 7890]), "1234567890.0");
        assert!(PgNumeric::from_sql(&Type::NUMERIC, &[0, 1]).is_err());
    }

    #[test]
    fn formats_times_like_postgres_text_output() {
        let t = time::Time::from_hms_micro(3, 4, 5, 120_000).unwrap();
        assert_eq!(fmt_time(t), "03:04:05.12");
        let d = time::Date::from_calendar_date(2024, time::Month::January, 2).unwrap();
        assert_eq!(fmt_date(d), "2024-01-02");
    }
}
