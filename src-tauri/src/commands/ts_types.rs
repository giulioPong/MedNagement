//! Tipi TypeScript per i valori che in Rust sono stringhe controllate a runtime (categorie,
//! condizioni dei denti, ...): unioni di letterali generate dalle stesse costanti usate dal
//! backend, così `src/api/generated/` non può divergere da quello che Rust accetta.
//!
//! I file si rigenerano con `npm run gen:types` (vedi `#[ts(export)]` sulle DTO).

use std::path::PathBuf;
use ts_rs::{Config, TS};

macro_rules! string_union {
    ($(#[doc = $doc:literal])* $name:ident = $values:expr) => {
        $(#[doc = $doc])*
        pub struct $name;

        impl TS for $name {
            type WithoutGenerics = Self;
            type OptionInnerType = Self;

            fn name(_: &Config) -> String {
                stringify!($name).to_owned()
            }
            fn inline(_: &Config) -> String {
                $values.iter().map(|v| format!("\"{v}\"")).collect::<Vec<_>>().join(" | ")
            }
            fn decl(cfg: &Config) -> String {
                format!("type {} = {};", Self::name(cfg), Self::inline(cfg))
            }
            fn decl_concrete(cfg: &Config) -> String {
                Self::decl(cfg)
            }
            fn output_path() -> Option<PathBuf> {
                Some(PathBuf::from(concat!(stringify!($name), ".ts")))
            }
        }
    };
}

string_union! {
    /// Categoria di un documento (`db::CATEGORY_TAGS`).
    CategoryTag = crate::db::CATEGORY_TAGS
}

string_union! {
    /// Condizione di un dente nell'odontogramma (`db::TOOTH_CONDITIONS`).
    ToothCondition = crate::db::TOOTH_CONDITIONS
}

string_union! {
    /// Stato di un appuntamento (`db::APPOINTMENT_STATUSES`).
    AppointmentStatus = crate::db::APPOINTMENT_STATUSES
}

string_union! {
    /// Sesso del paziente, come lo salva `db::patients`.
    Sex = ["M", "F"]
}

string_union! {
    /// Ruolo del genitore o tutore della scheda (`db::GUARDIAN_ROLES`).
    GuardianRole = crate::db::GUARDIAN_ROLES
}

string_union! {
    /// Ricifratura dei documenti con la nuova chiave principale (vedi `key_rotation.rs`).
    KeyRotationState = ["none", "running", "paused", "finished"]
}

string_union! {
    /// Problema trovato dalla verifica di integrità (vedi `system.rs`, `IntegrityProblem`).
    IntegrityProblemKind = ["missing", "corrupted", "mismatch"]
}
