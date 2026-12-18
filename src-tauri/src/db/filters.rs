//! Filtri dell'elenco dei pazienti: età, visite, richiami, denti, privacy, recapiti, documenti.
//! Ogni filtro toglie pazienti (AND); si combinano con la ricerca per nome e con l'ordinamento.

use super::patients::split_terms;
use super::*;
use rusqlite::types::Value;
use serde::Deserialize;

const MAX_AGE: u32 = 130;
const MAX_MONTHS: u32 = 240;

/// Richiamo ancora da fare (stessa regola di `list_recalls`, senza i suoi limiti di date).
#[derive(ts_rs::TS, Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub enum RecallFilter {
    /// La data è passata, da quanto non importa.
    Overdue,
    /// Da oggi ai prossimi 30, 60 o 90 giorni.
    Next30,
    Next60,
    Next90,
}

/// Recapito che manca. Vale anche quello del genitore o tutore: chi ce l'ha è raggiungibile.
#[derive(ts_rs::TS, Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub enum MissingContact {
    Phone,
    Email,
    /// Né telefono né email.
    Both,
}

/// Filtri dell'elenco; `null` o `false` = filtro spento.
#[derive(ts_rs::TS, Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[ts(export)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PatientFilters {
    /// Ha almeno una visita, e l'ultima è di più di tanti mesi fa.
    pub not_seen_months: Option<u32>,
    /// Nessuna visita nel diario (per esempio i pazienti importati).
    pub never_visited: bool,
    pub recall: Option<RecallFilter>,
    /// Almeno una visita da questa data (`YYYY-MM-DD`, compresa)…
    pub visited_from: Option<String>,
    /// …a questa, compresa.
    pub visited_to: Option<String>,
    /// Età compiuta a oggi, estremi compresi.
    pub age_min: Option<u32>,
    pub age_max: Option<u32>,
    /// Almeno un dente con carie o da estrarre.
    pub teeth_to_treat: bool,
    /// Almeno un dente con questa condizione.
    #[ts(as = "Option<crate::commands::ts_types::ToothCondition>")]
    pub tooth_condition: Option<String>,
    pub privacy_missing: bool,
    pub missing_contact: Option<MissingContact>,
    /// Ha (o, con `document_missing`, non ha) documenti di questa categoria, cestino escluso.
    #[ts(as = "Option<crate::commands::ts_types::CategoryTag>")]
    pub document_category: Option<String>,
    pub document_missing: bool,
}

/// Condizione SQL (dopo `WHERE`, alias `p` = patients) con i suoi argomenti, in ordine.
pub(super) struct Condition {
    pub sql: String,
    pub args: Vec<Value>,
}

impl Condition {
    fn and(&mut self, sql: &str) {
        self.sql.push_str(" AND ");
        self.sql.push_str(sql);
    }
    fn and_with(&mut self, sql: &str, arg: impl Into<Value>) {
        self.and(sql);
        self.args.push(arg.into());
    }
}

fn check_date(c: &Connection, d: &str) -> Result<()> {
    let ok: bool = c.query_row("SELECT coalesce(date(?1, '+0 days') = ?1, 0)", params![d], |r| r.get(0))?;
    if ok { Ok(()) } else { Err(DbError::InvalidInput("data del filtro non valida")) }
}

/// `None`: la ricerca non contiene nulla da cercare (es. solo `%`), quindi nessun risultato.
pub(super) fn condition(c: &Connection, query: &str, f: &PatientFilters) -> Result<Option<Condition>> {
    let mut w = Condition { sql: "p.deleted_at IS NULL".into(), args: vec![] };

    if !query.trim().is_empty() {
        let (long, short) = split_terms(query);
        if long.is_empty() && short.is_empty() {
            return Ok(None);
        }
        if !long.is_empty() {
            w.and_with("p.rowid IN (SELECT rowid FROM patients_fts WHERE patients_fts MATCH ?)", long.join(" "));
        }
        for t in short {
            w.and_with("(p.last_name LIKE ?", format!("{t}%"));
            w.sql.push_str(" OR p.first_name LIKE ?)");
            w.args.push(format!("{t}%").into());
        }
    }

    if let Some(m) = f.not_seen_months {
        if !(1..=MAX_MONTHS).contains(&m) {
            return Err(DbError::InvalidInput("numero di mesi non valido"));
        }
        // senza visite max() è NULL e il confronto non passa: quei pazienti hanno il loro filtro
        w.and_with(
            "(SELECT max(n.visit_date) FROM patient_notes n WHERE n.patient_id = p.id) < date('now','localtime',?)",
            format!("-{m} months"),
        );
    }
    if f.never_visited {
        w.and("NOT EXISTS (SELECT 1 FROM patient_notes n WHERE n.patient_id = p.id)");
    }
    if let Some(r) = f.recall {
        let today = "date('now','localtime')";
        let range = match r {
            RecallFilter::Overdue => format!("n.next_visit_date < {today}"),
            RecallFilter::Next30 | RecallFilter::Next60 | RecallFilter::Next90 => {
                let days = match r {
                    RecallFilter::Next30 => 30,
                    RecallFilter::Next60 => 60,
                    _ => 90,
                };
                format!("n.next_visit_date BETWEEN {today} AND date('now','localtime','+{days} days')")
            }
        };
        w.and(&format!("EXISTS (SELECT 1 FROM patient_notes n WHERE n.patient_id = p.id AND {} AND {range})", notes::RECALL_STILL_DUE));
    }
    let (from, to) = (f.visited_from.as_deref(), f.visited_to.as_deref());
    for d in [from, to].into_iter().flatten() {
        check_date(c, d)?;
    }
    if from.zip(to).is_some_and(|(a, b)| a > b) {
        return Err(DbError::InvalidInput("la data iniziale è dopo quella finale"));
    }
    if from.is_some() || to.is_some() {
        w.and("EXISTS (SELECT 1 FROM patient_notes n WHERE n.patient_id = p.id");
        if let Some(d) = from {
            w.and_with("n.visit_date >= ?", d.to_owned());
        }
        if let Some(d) = to {
            w.and_with("n.visit_date <= ?", d.to_owned());
        }
        w.sql.push(')');
    }

    if [f.age_min, f.age_max].into_iter().flatten().any(|a| a > MAX_AGE) {
        return Err(DbError::InvalidInput("età non valida"));
    }
    if f.age_min.zip(f.age_max).is_some_and(|(a, b)| a > b) {
        return Err(DbError::InvalidInput("l'età minima è più alta della massima"));
    }
    // anni compiuti, come `ageFrom` nell'interfaccia: uno in meno se il compleanno deve arrivare
    let age = "(CAST(strftime('%Y','now','localtime') AS INTEGER) - CAST(substr(p.birth_date,1,4) AS INTEGER)
                - (strftime('%m-%d','now','localtime') < substr(p.birth_date,6)))";
    if let Some(a) = f.age_min {
        w.and_with(&format!("{age} >= ?"), i64::from(a));
    }
    if let Some(a) = f.age_max {
        w.and_with(&format!("{age} <= ?"), i64::from(a));
    }

    if f.teeth_to_treat {
        w.and("EXISTS (SELECT 1 FROM tooth_conditions t WHERE t.patient_id = p.id AND t.condition IN ('carie', 'da_estrarre'))");
    }
    if let Some(k) = &f.tooth_condition {
        if !TOOTH_CONDITIONS.contains(&k.as_str()) {
            return Err(DbError::InvalidInput("condizione del dente non valida"));
        }
        w.and_with("EXISTS (SELECT 1 FROM tooth_conditions t WHERE t.patient_id = p.id AND t.condition = ?)", k.clone());
    }

    if f.privacy_missing {
        w.and("p.privacy_signed_on IS NULL");
    }
    let no_phone = "coalesce(trim(p.phone), '') = '' AND coalesce(trim(p.guardian_phone), '') = ''";
    let no_email = "coalesce(trim(p.email), '') = '' AND coalesce(trim(p.guardian_email), '') = ''";
    match f.missing_contact {
        None => {}
        Some(MissingContact::Phone) => w.and(no_phone),
        Some(MissingContact::Email) => w.and(no_email),
        Some(MissingContact::Both) => {
            w.and(no_phone);
            w.and(no_email);
        }
    }
    if let Some(k) = &f.document_category {
        if !CATEGORY_TAGS.contains(&k.as_str()) {
            return Err(DbError::InvalidInput("categoria non valida"));
        }
        let not = if f.document_missing { "NOT " } else { "" };
        w.and_with(
            &format!("{not}EXISTS (SELECT 1 FROM documents d WHERE d.patient_id = p.id AND d.deleted_at IS NULL AND d.category_tag = ?)"),
            k.clone(),
        );
    }
    Ok(Some(w))
}
