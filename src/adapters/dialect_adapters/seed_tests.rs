//! Unit tests for DialectAdapter live-first and opt-in emulation connection behavior.

#[cfg(test)]
mod tests {
    use super::super::seed::*;
    use crate::adapters::DatabaseAdapter;
    use crate::common::types::ConnectionMode;
    use crate::common::types::Server;
    use crate::core::errors::DbCoreError;

    fn server(key: &str) -> Server {
        Server {
            client: key.to_string(),
            host: Some("db.example.test".to_string()),
            port: Some(3306),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn dialects_without_driver_refuse_to_connect_without_opt_in() {
        let mut custom = DialectAdapter::new("oracle", &server("oracle"), None);
        let err = custom.connect().await.expect_err("must not connect");
        assert!(
            matches!(err, DbCoreError::LiveConnectionNotImplemented(_)),
            "oracle: {err}"
        );
        assert!(err.to_string().contains("not implemented"));

        for key in ["mysql", "mariadb", "sqlserver", "cassandra"] {
            let mut srv = server(key);
            srv.host = Some("127.0.0.1".to_string());
            srv.port = Some(1);
            let mut adapter = DialectAdapter::new(key, &srv, None);
            let err = adapter
                .connect()
                .await
                .expect_err("must not silently emulate");
            assert!(
                matches!(err, DbCoreError::ConnectionFailed { .. }),
                "{key}: {err}"
            );
            assert!(adapter.query("SELECT 1").is_err(), "{key}");
            assert!(adapter.execute_query("SELECT * FROM users").await.is_err());
        }
    }

    #[tokio::test]
    async fn opted_in_dialects_report_emulated_mode() {
        for key in ["mysql", "mariadb", "sqlserver", "cassandra"] {
            let mut adapter =
                DialectAdapter::new(key, &server(key), None).with_emulation_allowed(true);
            adapter.connect().await.expect("emulated connect");
            assert_eq!(adapter.connection_mode(), ConnectionMode::Emulated);
        }
    }
}
