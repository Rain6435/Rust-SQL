//! Core engine modules for configuration, cryptography, SQL parsing/formatting, safety,
//! parameter binding, bookmarks, result operations, export, SSH tunneling, and validation.

pub mod ai_assistant;
pub mod appdb;
pub mod bookmarks;
pub mod catalog;
pub mod completion;
pub mod completion_extra;
pub mod config;
pub mod connection_string;
pub mod crypto;
pub mod dba;
pub mod dba_dump;
pub mod errors;
pub mod explain_plan;
pub mod explain_text;
pub mod export;
pub mod filters;
pub mod grid_edit;
pub mod history;
pub mod import;
pub mod keys;
pub mod paging;
pub mod params;
pub mod profile_import;
pub mod result_ops;
pub mod safety;
pub mod schema_designer;
pub mod schema_diff;
pub mod servers;
pub mod sql_formatter;
pub mod sql_identifier;
pub mod table_browse;
pub mod tunnel;
pub mod updater;
pub mod validators;
pub mod workspace;
