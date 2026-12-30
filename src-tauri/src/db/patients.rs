//! Pazienti: creazione, modifica, cestino e ricerca full-text.

use super::*;

/// Esito della ricerca di un paziente già presente (import dello storico).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatientMatch {
    None,
    Active(String),
    /// Esiste ma è nel cestino: va ripristinato prima, non si duplica.
    InTrash(String),
    /// Più schede attive con stessi nome, cognome e data: serve una scelta a mano.
    Ambiguous,
}

impl Db {
    /// Nuova scheda (dati e recapiti nello stesso INSERT: un solo CREATE_PATIENT nel registro).
    pub fn create_patient(&self, f: &PatientFields) -> Result<String> {
        let (first, last, birth, fiscal_code) = (f.first_name, f.last_name, f.birth_date, f.fiscal_code);
        let (phone, email) = normalize_contacts(f.phone, f.email)?;
        let address = normalize_address(f.address)?;
        let (sex, place, place_code) = normalize_birth_place(f.sex, f.birth_place, f.birth_place_code)?;
        let g = normalize_guardian(f.guardian)?;
        let (first, last) = (first.trim(), last.trim());
        if first.is_empty() || last.is_empty() {
            return Err(DbError::InvalidInput("nome e cognome obbligatori"));
        }
        let cf = normalize_fiscal_code(fiscal_code);
        if let Some(cf) = &cf
            && (cf.len() != 16 || !cf.chars().all(|c| c.is_ascii_alphanumeric()))
        {
            return Err(DbError::InvalidInput("codice fiscale non valido"));
        }
        self.tx(|c| {
            check_birth_date(c, birth)?;
            if let Some(cf) = &cf
                && let Some(existing_id) = active_patient_by_cf(c, cf, None)?
            {
                return Err(DbError::DuplicateFiscalCode { existing_id });
            }
            let id = new_uuid();
            c.execute(
                "INSERT INTO patients (id, first_name, last_name, birth_date, fiscal_code, phone, email, address,
                                       sex, birth_place, birth_place_code, guardian_role, guardian_name,
                                       guardian_fiscal_code, guardian_phone, guardian_email)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
                params![
                    id, first, last, birth, cf, phone, email, address, sex, place, place_code,
                    g.as_ref().map(|g| &g.role), g.as_ref().map(|g| &g.name), g.as_ref().and_then(|g| g.fiscal_code.as_ref()),
                    g.as_ref().and_then(|g| g.phone.as_ref()), g.as_ref().and_then(|g| g.email.as_ref())
                ],
            )?;
            self.audit_append(c, "CREATE_PATIENT", Some(&id), None)?;
            Ok(id)
        })
    }

    /// Sposta nel cestino il paziente e tutti i suoi documenti attivi (stesso timestamp,
    /// così il ripristino riporta indietro solo quelli).
    pub fn soft_delete_patient(&self, id: &str) -> Result<()> {
        self.tx(|c| {
            let st: Option<Option<String>> = c
                .query_row("SELECT deleted_at FROM patients WHERE id = ?1", params![id], |r| r.get(0))
                .optional()?;
            match st {
                None => Err(DbError::NotFound),
                Some(Some(_)) => Err(DbError::InvalidState("paziente già nel cestino")),
                Some(None) => {
                    super::documents::check_trash_room(c)?;
                    let ts = now(c)?;
                    let n = c.execute(
                        "UPDATE documents SET deleted_at = ?1, trashed_with_patient = 1
                         WHERE patient_id = ?2 AND deleted_at IS NULL",
                        params![ts, id],
                    )?;
                    c.execute("UPDATE patients SET deleted_at = ?1 WHERE id = ?2", params![ts, id])?;
                    self.audit_append(c, "DELETE_PATIENT", Some(id), Some(&format!("documents={n}")))
                }
            }
        })
    }

    /// Fallisce se nel frattempo il codice fiscale è stato usato da un altro paziente attivo.
    pub fn restore_patient(&self, id: &str) -> Result<()> {
        self.restore_patient_inner(id, false)
    }

    /// Ripristino quando il codice fiscale della scheda è stato nel frattempo assegnato a
    /// un'altra scheda attiva: il codice viene tolto da questa, nella stessa transazione.
    pub fn restore_patient_without_fiscal_code(&self, id: &str) -> Result<()> {
        self.restore_patient_inner(id, true)
    }

    fn restore_patient_inner(&self, id: &str, clear_fiscal_code: bool) -> Result<()> {
        self.tx(|c| {
            let row: Option<(Option<String>, Option<String>, Option<String>)> = c
                .query_row("SELECT deleted_at, fiscal_code, updated_at FROM patients WHERE id = ?1", params![id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .optional()?;
            let (ts, cf, version) = row.ok_or(DbError::NotFound)?;
            ts.ok_or(DbError::InvalidState("il paziente non è nel cestino"))?;
            let cleared = clear_fiscal_code && cf.is_some();
            if cleared {
                c.execute("UPDATE patients SET fiscal_code = NULL, updated_at = ?2 WHERE id = ?1", params![id, next_version(c, version.as_deref())?])?;
            } else if let Some(cf) = cf
                && let Some(existing_id) = active_patient_by_cf(c, &cf, Some(id))?
            {
                return Err(DbError::DuplicateFiscalCode { existing_id });
            }
            let n = c.execute(
                "UPDATE documents SET deleted_at = NULL, trashed_with_patient = 0
                 WHERE patient_id = ?1 AND trashed_with_patient = 1",
                params![id],
            )?;
            c.execute("UPDATE patients SET deleted_at = NULL WHERE id = ?1", params![id])?;
            let details = if cleared { format!("documents={n};fiscal_code_cleared=1") } else { format!("documents={n}") };
            self.audit_append(c, "RESTORE_PATIENT", Some(id), Some(&details))
        })
    }

    /// Modifica dati e recapiti di un paziente attivo (stessi controlli della creazione); un
    /// recapito `None` o vuoto viene cancellato.
    /// `base` è l'`updated_at` letto da chi salva: se nel frattempo è cambiato, `StaleData`.
    pub fn update_patient_from(&self, id: &str, base: Option<&str>, f: &PatientFields) -> Result<()> {
        let birth = f.birth_date;
        let (phone, email) = normalize_contacts(f.phone, f.email)?;
        let address = normalize_address(f.address)?;
        let (sex, place, place_code) = normalize_birth_place(f.sex, f.birth_place, f.birth_place_code)?;
        let g = normalize_guardian(f.guardian)?;
        let (first, last, cf) = clean_patient_fields(f.first_name, f.last_name, f.fiscal_code)?;
        self.tx(|c| {
            let st: Option<Option<String>> = c
                .query_row("SELECT deleted_at FROM patients WHERE id = ?1", params![id], |r| r.get(0))
                .optional()?;
            match st {
                None => return Err(DbError::NotFound),
                Some(Some(_)) => return Err(DbError::PatientInTrash),
                Some(None) => {}
            }
            let current: Option<String> = c.query_row("SELECT updated_at FROM patients WHERE id = ?1", params![id], |r| r.get(0))?;
            if current.as_deref() != base {
                return Err(DbError::StaleData);
            }
            let version = next_version(c, base)?;
            check_birth_date(c, birth)?;
            if let Some(cf) = &cf
                && let Some(existing_id) = active_patient_by_cf(c, cf, Some(id))?
            {
                return Err(DbError::DuplicateFiscalCode { existing_id });
            }
            c.execute(
                "UPDATE patients SET first_name = ?1, last_name = ?2, birth_date = ?3, fiscal_code = ?4,
                                     phone = ?6, email = ?7, address = ?8,
                                     sex = ?9, birth_place = ?10, birth_place_code = ?11,
                                     guardian_role = ?12, guardian_name = ?13, guardian_fiscal_code = ?14,
                                     guardian_phone = ?15, guardian_email = ?16,
                                     updated_at = ?17
                 WHERE id = ?5",
                params![
                    first, last, birth, cf, id, phone, email, address, sex, place, place_code,
                    g.as_ref().map(|g| &g.role), g.as_ref().map(|g| &g.name), g.as_ref().and_then(|g| g.fiscal_code.as_ref()),
                    g.as_ref().and_then(|g| g.phone.as_ref()), g.as_ref().and_then(|g| g.email.as_ref()),
                    version
                ],
            )?;
            self.audit_append(c, "UPDATE_PATIENT", Some(id), None)
        })
    }

    /// Modifica sopra la versione attuale, qualunque sia: solo per preparare i dati nei test.
    #[cfg(test)]
    pub fn update_patient(&self, id: &str, f: &PatientFields) -> Result<()> {
        let base = self.get_patient(id)?.updated_at;
        self.update_patient_from(id, base.as_deref(), f)
    }

    /// Ultima modifica della scheda (UTC, ISO), dal registro degli accessi: anagrafica,
    /// anamnesi, visite, odontogramma, informativa, e i documenti (caricati, spostati nel
    /// cestino o ripristinati, cambiati). Le sole aperture non contano.
    pub fn patient_last_change(&self, id: &str) -> Result<Option<String>> {
        Ok(self.conn.prepare_cached(Self::PATIENT_LAST_CHANGE_SQL)?.query_row(params![id], |r| r.get(0))?)
    }

    /// Due ricerche su `audit_by_target` (MULTI-INDEX OR), non una scansione del registro: lo
    /// controlla il test `ultima_modifica_della_scheda_usa_gli_indici_del_registro`.
    pub(super) const PATIENT_LAST_CHANGE_SQL: &str = "SELECT max(timestamp) FROM audit_log
             WHERE (target_id = ?1 AND action IN ('CREATE_PATIENT', 'UPDATE_PATIENT', 'RESTORE_PATIENT'))
                OR (target_id IN (SELECT id FROM documents WHERE patient_id = ?1)
                    AND action IN ('UPLOAD_FILE', 'DELETE_FILE', 'RESTORE_FILE', 'UPDATE_DOCUMENT', 'REASSIGN_DOCUMENT'))";

    /// `Ok(true)` se il paziente esiste ed è attivo, `Ok(false)` se è nel cestino,
    /// `Err(NotFound)` se non esiste.
    pub fn patient_active(&self, id: &str) -> Result<bool> {
        let st: Option<Option<String>> = self
            .conn
            .query_row("SELECT deleted_at FROM patients WHERE id = ?1", params![id], |r| r.get(0))
            .optional()?;
        st.map(|d| d.is_none()).ok_or(DbError::NotFound)
    }

    // ───── ricerca ─────

    /// - Termini >= 3 caratteri: FTS5 (sottostringa, ordinati per rank).
    /// - Termini di 1–2 caratteri: prefisso su cognome O nome (LIKE).
    /// - Più termini: tutti devono corrispondere (AND).
    pub fn search_patients(&self, input: &str, limit: u32) -> Result<Vec<PatientHit>> {
        let (long, short) = split_terms(input);
        if long.is_empty() && short.is_empty() {
            return Ok(vec![]);
        }
        let mut args: Vec<Value> = Vec::new();
        let mut sql = String::from("SELECT p.id, p.first_name, p.last_name, p.birth_date ");
        
        let order = if long.is_empty() {
            sql.push_str("FROM patients p WHERE p.deleted_at IS NULL");
            "ORDER BY p.last_name COLLATE NOCASE, p.first_name COLLATE NOCASE"
        } else {
            sql.push_str(
                "FROM patients_fts JOIN patients p ON p.rowid = patients_fts.rowid
                 WHERE patients_fts MATCH ? AND p.deleted_at IS NULL",
            );
            args.push(Value::Text(long.join(" ")));
            "ORDER BY rank"
        };
        for t in &short {
            sql.push_str(" AND (p.last_name LIKE ? OR p.first_name LIKE ?)");
            let pat = format!("{t}%");
            args.push(Value::Text(pat.clone()));
            args.push(Value::Text(pat));
        }
        sql.push_str(&format!(" {order} LIMIT ?"));
        args.push(Value::Integer(limit as i64));

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(args), |r| {
            Ok(PatientHit { id: r.get(0)?, first_name: r.get(1)?, last_name: r.get(2)?, birth_date: r.get(3)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Annota l'apertura della scheda (per "Aperte di recente"). Non è un evento del registro:
    /// quello è VIEW_PATIENT, scritto a parte.
    pub fn touch_patient_opened(&self, id: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO patient_opened (patient_id, opened_at) VALUES (?1, strftime('%Y-%m-%dT%H:%M:%fZ','now'))
             ON CONFLICT(patient_id) DO UPDATE SET opened_at = excluded.opened_at",
            params![id],
        )?;
        Ok(())
    }

    /// Pazienti fuori dal cestino, ordinati e a pagine. Restituisce anche il totale.
    pub fn list_patients(&self, sort: PatientSort, limit: u32, offset: u32) -> Result<(Vec<PatientListItem>, u32)> {
        self.filter_patients("", &PatientFilters::default(), sort, limit, offset)
    }

    /// Come `list_patients`, solo i pazienti che corrispondono alla ricerca (stesse regole di
    /// `search_patients`; vuota = tutti) e a tutti i filtri accesi.
    pub fn filter_patients(
        &self, query: &str, filters: &PatientFilters, sort: PatientSort, limit: u32, offset: u32,
    ) -> Result<(Vec<PatientListItem>, u32)> {
        let Some(cond) = super::filters::condition(&self.conn, query, filters)? else {
            return Ok((vec![], 0));
        };
        let total: i64 =
            self.conn.query_row(&format!("SELECT count(*) FROM patients p WHERE {}", cond.sql), params_from_iter(&cond.args), |r| r.get(0))?;
        let order = match sort {
            PatientSort::Created => "p.created_at DESC, p.id",
            PatientSort::LastOpened => "v.opened_at IS NULL, v.opened_at DESC, p.created_at DESC, p.id",
            PatientSort::Name => "p.last_name COLLATE NOCASE, p.first_name COLLATE NOCASE, p.id",
            PatientSort::Youngest => "p.birth_date DESC, p.last_name COLLATE NOCASE, p.id",
            PatientSort::Oldest => "p.birth_date ASC, p.last_name COLLATE NOCASE, p.id",
        };
        let sql = format!(
            "SELECT p.id, p.first_name, p.last_name, p.birth_date, p.created_at, v.opened_at,
                    (SELECT count(*) FROM documents d WHERE d.patient_id = p.id AND d.deleted_at IS NULL)
             FROM patients p
             LEFT JOIN patient_opened v ON v.patient_id = p.id
             WHERE {}
             ORDER BY {order} LIMIT ? OFFSET ?",
            cond.sql
        );
        let mut args = cond.args;
        args.extend([Value::Integer(limit.into()), Value::Integer(offset.into())]);
        let mut st = self.conn.prepare(&sql)?;
        let items = st
            .query_map(params_from_iter(args), |r| {
                Ok(PatientListItem {
                    id: r.get(0)?,
                    first_name: r.get(1)?,
                    last_name: r.get(2)?,
                    birth_date: r.get(3)?,
                    created_at: r.get(4)?,
                    last_opened: r.get(5)?,
                    documents: r.get::<_, i64>(6)? as u32,
                    summary: ClinicalSummary::default(),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(st);
        let mut items = items;
        for it in &mut items {
            it.summary = self.clinical_summary(&it.id)?;
        }
        Ok((items, total as u32))
    }

    /// Riassunto clinico (vedi `ClinicalSummary`). Poche letture su indici: va bene anche
    /// per ogni riga di una pagina dell'elenco.
    pub fn clinical_summary(&self, id: &str) -> Result<ClinicalSummary> {
        const MAX_ALLERGY_CHARS: usize = 60;
        let allergies: Option<String> = self
            .conn
            .prepare_cached("SELECT allergies FROM patient_anamnesis WHERE patient_id = ?1")?
            .query_row(params![id], |r| r.get(0))
            .optional()?;
        let allergies = allergies.map(|a| a.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|a| !a.is_empty()).map(|a| {
            if a.chars().count() > MAX_ALLERGY_CHARS {
                format!("{}…", a.chars().take(MAX_ALLERGY_CHARS - 1).collect::<String>().trim_end())
            } else {
                a
            }
        });
        let mut st = self.conn.prepare_cached(
            "SELECT DISTINCT tooth FROM tooth_conditions
             WHERE patient_id = ?1 AND condition IN ('carie', 'da_estrarre') ORDER BY tooth",
        )?;
        let to_treat = st
            .query_map(params![id], |r| r.get::<_, i64>(0))?
            .map(|t| t.map(|t| t as u8))
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let last_visit: Option<(String, String)> = self
            .conn
            .prepare_cached(
                "SELECT visit_date, reason FROM patient_notes
                 WHERE patient_id = ?1 ORDER BY visit_date DESC, created_at DESC LIMIT 1",
            )?
            .query_row(params![id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        // stesso testo a ogni chiamata: la cache delle istruzioni lo riconosce
        let next_visit: Option<String> = self
            .conn
            .prepare_cached(
                &format!(
                    "SELECT n.next_visit_date FROM patient_notes n WHERE n.patient_id = ?1 AND {}
                     ORDER BY n.visit_date DESC, n.created_at DESC LIMIT 1",
                    super::notes::RECALL_STILL_DUE
                ),
            )?
            .query_row(params![id], |r| r.get(0))
            .optional()?;
        let next_appointment: Option<(String, u16)> = self
            .conn
            .prepare_cached(
                "SELECT day, start_min FROM appointments
                 WHERE patient_id = ?1 AND status = 'fissato' AND day >= date('now','localtime')
                 ORDER BY day, start_min LIMIT 1",
            )?
            .query_row(params![id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let visits: i64 = self.conn.query_row("SELECT count(*) FROM patient_notes WHERE patient_id = ?1", params![id], |r| r.get(0))?;
        Ok(ClinicalSummary { allergies, to_treat, last_visit, next_visit, next_appointment, visits: visits as u32 })
    }

    /// Legge un paziente (anche se nel cestino: `deleted_at` lo dice). Non scrive l'audit:
    /// per VIEW_PATIENT usa `log_audit` dal chiamante quando la scheda viene davvero aperta.
    pub fn get_patient(&self, id: &str) -> Result<PatientRecord> {
        self.conn
            .query_row(
                "SELECT id, first_name, last_name, birth_date, fiscal_code, created_at, deleted_at, phone, email, address,
                        sex, birth_place, birth_place_code,
                        guardian_role, guardian_name, guardian_fiscal_code, guardian_phone, guardian_email, updated_at
                 FROM patients WHERE id = ?1",
                params![id],
                |r| {
                    Ok(PatientRecord {
                        id: r.get(0)?, first_name: r.get(1)?, last_name: r.get(2)?, birth_date: r.get(3)?,
                        fiscal_code: r.get(4)?, created_at: r.get(5)?, deleted_at: r.get(6)?,
                        phone: r.get(7)?, email: r.get(8)?, address: r.get(9)?,
                        sex: r.get(10)?, birth_place: r.get(11)?, birth_place_code: r.get(12)?,
                        guardian: match (r.get::<_, Option<String>>(13)?, r.get::<_, Option<String>>(14)?) {
                            (Some(role), Some(name)) => Some(Guardian {
                                role, name, fiscal_code: r.get(15)?, phone: r.get(16)?, email: r.get(17)?,
                            }),
                            _ => None,
                        },
                        updated_at: r.get(18)?,
                    })
                },
            )
            .optional()?
            .ok_or(DbError::NotFound)
    }
}

/// Divide l'input in termini "lunghi" (>= 3 caratteri → FTS5 trigram, già
/// racchiusi tra virgolette) e "corti" (1–2 caratteri → prefisso con LIKE,
/// dove i wildcard % e _ vengono rimossi).
pub(super) fn split_terms(input: &str) -> (Vec<String>, Vec<String>) {
    let (mut long, mut short) = (Vec::new(), Vec::new());
    for t in input.split_whitespace() {
        if t.chars().count() >= 3 {
            long.push(format!("\"{}\"", t.replace('"', "\"\"")));
        } else {
            let clean: String = t.chars().filter(|c| *c != '%' && *c != '_').collect();
            if !clean.is_empty() {
                short.push(clean);
            }
        }
    }
    (long, short)
}

impl Db {
    /// Paziente già presente per l'import. Con codice fiscale si cerca prima quello; poi
    /// cognome, nome (senza distinguere maiuscole) e data di nascita, escludendo le schede
    /// con un codice fiscale diverso (sono altre persone).
    pub fn find_patient_for_import(&self, first: &str, last: &str, birth: &str, fiscal_code: Option<&str>) -> Result<PatientMatch> {
        let cf = normalize_fiscal_code(fiscal_code);
        if let Some(cf) = &cf {
            let by_cf: Vec<(String, Option<String>)> = {
                let mut st = self.conn.prepare("SELECT id, deleted_at FROM patients WHERE fiscal_code = ?1")?;
                let rows = st.query_map(params![cf], |r| Ok((r.get(0)?, r.get(1)?)))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            if let Some((id, _)) = by_cf.iter().find(|(_, del)| del.is_none()) {
                return Ok(PatientMatch::Active(id.clone()));
            }
            if let Some((id, _)) = by_cf.first() {
                return Ok(PatientMatch::InTrash(id.clone()));
            }
        }
        // il confronto dei nomi si fa qui: `lower()` di SQLite conosce solo le lettere ASCII, e
        // "NICOLÒ" non sarebbe la stessa persona di "Nicolò"
        let (first, last) = (first.trim().to_lowercase(), last.trim().to_lowercase());
        let mut rows: Vec<(String, Option<String>, Option<String>)> = Vec::new();
        {
            let mut st =
                self.conn.prepare("SELECT id, deleted_at, fiscal_code, first_name, last_name FROM patients WHERE birth_date = ?1")?;
            let mut found = st.query(params![birth])?;
            while let Some(r) = found.next()? {
                if r.get::<_, String>(3)?.to_lowercase() == first && r.get::<_, String>(4)?.to_lowercase() == last {
                    rows.push((r.get(0)?, r.get(1)?, r.get(2)?));
                }
            }
        }
        let same_person: Vec<_> =
            rows.into_iter().filter(|(_, _, other)| cf.is_none() || other.is_none() || *other == cf).collect();
        let active: Vec<_> = same_person.iter().filter(|(_, del, _)| del.is_none()).collect();
        Ok(match active.len() {
            1 => PatientMatch::Active(active[0].0.clone()),
            0 => match same_person.first() {
                Some((id, _, _)) => PatientMatch::InTrash(id.clone()),
                None => PatientMatch::None,
            },
            _ => PatientMatch::Ambiguous,
        })
    }

    /// Data di nascita accettabile (stesse regole di `create_patient`).
    pub fn is_valid_birth_date(&self, birth: &str) -> Result<bool> {
        match check_birth_date(&self.conn, birth) {
            Ok(()) => Ok(true),
            Err(DbError::InvalidInput(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }
}

/// Cellulare ed email puliti e controllati. Vuoti = `None`.
/// - telefono: cifre con eventuali spazi, `+` iniziale, `-`, `.`, `/` e parentesi; da 6 a 15 cifre;
/// - email: una sola `@`, niente spazi, un punto nel dominio, al massimo 254 caratteri.
pub fn normalize_contacts(phone: Option<&str>, email: Option<&str>) -> Result<(Option<String>, Option<String>)> {
    let phone = phone.map(str::trim).filter(|p| !p.is_empty());
    let phone = match phone {
        None => None,
        Some(p) => {
            let digits = p.chars().filter(char::is_ascii_digit).count();
            let chars_ok = p.chars().enumerate().all(|(i, c)| {
                c.is_ascii_digit() || matches!(c, ' ' | '-' | '.' | '/' | '(' | ')') || (c == '+' && i == 0)
            });
            if !chars_ok || !(6..=15).contains(&digits) || p.chars().count() > 30 {
                return Err(DbError::InvalidInput("numero di cellulare non valido"));
            }
            Some(p.split_whitespace().collect::<Vec<_>>().join(" "))
        }
    };
    let email = email.map(str::trim).filter(|e| !e.is_empty());
    let email = match email {
        None => None,
        Some(e) => {
            let ok = e.chars().count() <= 254
                && !e.chars().any(|c| c.is_whitespace() || c.is_control())
                && match e.split_once('@') {
                    Some((local, domain)) => {
                        !local.is_empty()
                            && !domain.contains('@')
                            && domain.contains('.')
                            && !domain.starts_with('.')
                            && !domain.ends_with('.')
                    }
                    None => false,
                };
            if !ok {
                return Err(DbError::InvalidInput("indirizzo email non valido"));
            }
            Some(e.to_string())
        }
    };
    Ok((phone, email))
}

/// Indirizzo su una riga: spazi e a capo ridotti a uno spazio, da 3 a 300 caratteri. Vuoto = `None`.
pub fn normalize_address(address: Option<&str>) -> Result<Option<String>> {
    let a = address.map(|a| a.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|a| !a.is_empty());
    match a {
        None => Ok(None),
        Some(a) if a.chars().count() < 3 || a.chars().count() > 300 || a.chars().any(char::is_control) => {
            Err(DbError::InvalidInput("indirizzo non valido"))
        }
        Some(a) => Ok(Some(a)),
    }
}

/// Sesso (`M`/`F`), luogo di nascita (una riga, 1–100 caratteri) e codice catastale (`H501`,
/// maiuscolo), tutti facoltativi e indipendenti. Vuoto = `None`.
pub fn normalize_birth_place(
    sex: Option<&str>,
    place: Option<&str>,
    code: Option<&str>,
) -> Result<(Option<String>, Option<String>, Option<String>)> {
    let sex = match sex.map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(s) if s.eq_ignore_ascii_case("M") || s.eq_ignore_ascii_case("F") => Some(s.to_ascii_uppercase()),
        Some(_) => return Err(DbError::InvalidInput("sesso non valido")),
    };
    let place = place.map(|p| p.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|p| !p.is_empty());
    if place.as_ref().is_some_and(|p| p.chars().count() > 100 || p.chars().any(char::is_control)) {
        return Err(DbError::InvalidInput("luogo di nascita non valido"));
    }
    let code = code.map(|c| c.trim().to_ascii_uppercase()).filter(|c| !c.is_empty());
    if let Some(c) = &code {
        let b = c.as_bytes();
        if b.len() != 4 || !b[0].is_ascii_uppercase() || !b[1..].iter().all(u8::is_ascii_digit) {
            return Err(DbError::InvalidInput("codice catastale del luogo di nascita non valido (es. H501)"));
        }
    }
    Ok((sex, place, code))
}

/// Genitore o tutore: ruolo conosciuto, nome (1–200 caratteri, una riga), codice fiscale di 16
/// lettere e cifre, recapiti con gli stessi controlli di quelli del paziente. Tutto vuoto =
/// nessun referente; senza nome ma con altri dati è un errore (il referente va identificato).
/// Ruoli del referente: genitore, tutore legale, amministratore di sostegno (CHECK della V11).
pub const GUARDIAN_ROLES: [&str; 3] = ["genitore", "tutore", "amministratore"];

pub fn normalize_guardian(g: Option<GuardianFields>) -> Result<Option<Guardian>> {
    let Some(g) = g else { return Ok(None) };
    let name = g.name.split_whitespace().collect::<Vec<_>>().join(" ");
    let cf = normalize_fiscal_code(g.fiscal_code);
    let (phone, email) = normalize_contacts(g.phone, g.email)?;
    if name.is_empty() {
        return if cf.is_none() && phone.is_none() && email.is_none() {
            Ok(None)
        } else {
            Err(DbError::InvalidInput("indica cognome e nome del genitore o tutore"))
        };
    }
    if name.chars().count() > 200 || name.chars().any(char::is_control) {
        return Err(DbError::InvalidInput("nome del genitore o tutore non valido"));
    }
    let role = g.role.trim().to_ascii_lowercase();
    if !GUARDIAN_ROLES.contains(&role.as_str()) {
        return Err(DbError::InvalidInput("ruolo del genitore o tutore non valido"));
    }
    if let Some(cf) = &cf
        && (cf.len() != 16 || !cf.chars().all(|c| c.is_ascii_alphanumeric()))
    {
        return Err(DbError::InvalidInput("codice fiscale del genitore o tutore non valido"));
    }
    Ok(Some(Guardian { role, name, fiscal_code: cf, phone, email }))
}
