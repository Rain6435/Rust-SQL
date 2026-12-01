//! Unit tests for data import column mapping state.

#[cfg(test)]
mod tests {
    use super::super::modal_import::*;

    #[test]
    fn remap_matches_by_name_and_skipped_columns_are_left_out() {
        let mut st = ImportModalState {
            data: Some(crate::core::import::parse_csv("Id,x,NAME\n1,2,3\n", b',').unwrap()),
            target_columns: vec!["id".into(), "name".into()],
            ..Default::default()
        };
        st.remap();
        assert_eq!(
            st.mapping,
            vec![Some("id".into()), None, Some("name".into())]
        );
        let m = st.mappings();
        assert_eq!(m.len(), 2);
        assert_eq!((m[1].source, m[1].target.as_str()), (2, "name"));
    }
}
