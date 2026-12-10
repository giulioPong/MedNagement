import { describe, expect, it } from "vitest";
import { computedFiscalCode, emailError, guardianValues, isPatientDirty, phoneError, toPatientInput, validatePatient, type PatientValues } from "./patientValidation";

const base: PatientValues = {
  lastName: "Rossi",
  firstName: "Mario",
  birthDate: "1980-05-12",
  fiscalCode: "",
  phone: "",
  email: "",
  address: "",
  sex: "",
  birthPlace: { name: "", code: "" },
  guardian: guardianValues(null),
};
const v = (over: Partial<PatientValues>): PatientValues => ({ ...base, ...over });

describe("validatePatient", () => {
  it("un modulo minimo è valido", () => {
    expect(validatePatient(base)).toEqual({});
  });

  it("riporta tutti gli errori insieme", () => {
    const e = validatePatient(v({ lastName: " ", firstName: "", birthDate: "", phone: "12", email: "x@y", address: "ab" }));
    expect(Object.keys(e).sort()).toEqual(["address", "birthDate", "email", "firstName", "lastName", "phone"]);
  });

  it("distingue la data mancante da quella scritta male", () => {
    expect(validatePatient(v({ birthDate: "" })).birthDate).toBe("Indica la data di nascita.");
    expect(validatePatient(v({ birthDate: null })).birthDate).toMatch(/non è valida/);
  });

  it("codice fiscale: 16 lettere e cifre, spazi e minuscole ammessi", () => {
    expect(validatePatient(v({ fiscalCode: "rss mra 80e12 h501i" })).fiscalCode).toBeUndefined();
    expect(validatePatient(v({ fiscalCode: "RSSMRA80E12H501" })).fiscalCode).toMatch(/16 lettere/);
    expect(validatePatient(v({ fiscalCode: "RSSMRA80E12H501I!" })).fiscalCode).toMatch(/16 lettere/);
  });

  it("codice catastale: una lettera e tre cifre", () => {
    expect(validatePatient(v({ birthPlace: { name: "Roma", code: "h501" } })).birthPlaceCode).toBeUndefined();
    expect(validatePatient(v({ birthPlace: { name: "", code: "H50" } })).birthPlaceCode).toMatch(/Una lettera e tre cifre/);
  });
});

describe("contatti (stessi limiti di Rust)", () => {
  it.each([
    ["333 123 4567", null],
    ["+39 (06) 1234.5678", null],
    ["12345", "Il numero di cellulare non è valido."],
    ["1234567890123456", "Il numero di cellulare non è valido."],
    ["333-ABC-4567", "Il numero di cellulare non è valido."],
  ])("telefono %s", (raw, expected) => expect(phoneError(raw)).toBe(expected));

  it.each([
    ["mario.rossi@example.it", null],
    ["mario@example", "L'indirizzo email non è valido."],
    ["mario rossi@example.it", "L'indirizzo email non è valido."],
    ["mario@.example.it", "L'indirizzo email non è valido."],
    ["mario@example.it.", "L'indirizzo email non è valido."],
  ])("email %s", (raw, expected) => expect(emailError(raw)).toBe(expected));
});

describe("computedFiscalCode", () => {
  it("solo con tutti i dati, poi calcolato", () => {
    expect(computedFiscalCode(base)).toBeNull();
    expect(computedFiscalCode(v({ sex: "M", birthPlace: { name: "Roma", code: "H501" } }))).toBe("RSSMRA80E12H501I");
  });
});

describe("toPatientInput", () => {
  it("ripulisce i dati come li salva Rust", () => {
    const input = toPatientInput(
      v({ lastName: " Rossi ", fiscalCode: "rssmra80e12h501i", phone: " 333 1234567 ", address: " Via   Roma  12 ", birthPlace: { name: " San  Marino ", code: "z130" } }),
    );
    expect(input).toEqual({
      firstName: "Mario",
      lastName: "Rossi",
      birthDate: "1980-05-12",
      fiscalCode: "RSSMRA80E12H501I",
      phone: "333 1234567",
      email: null,
      address: "Via Roma 12",
      sex: null,
      birthPlace: "San Marino",
      birthPlaceCode: "Z130",
      guardian: null,
    });
  });

  it("genitore o tutore: ripulito, oppure null se vuoto", () => {
    const g = { ...guardianValues(null), role: "tutore" as const, name: " Bianchi   Anna ", fiscalCode: "bnchnn70a41h501z", phone: " 347 1234567 " };
    expect(toPatientInput(v({ guardian: g }))?.guardian).toEqual({
      role: "tutore",
      name: "Bianchi Anna",
      fiscalCode: "BNCHNN70A41H501Z",
      phone: "347 1234567",
      email: null,
    });
    // il ruolo da solo non è un referente
    expect(toPatientInput(v({ guardian: { ...guardianValues(null), role: "amministratore" } }))?.guardian).toBeNull();
  });

  it("genitore o tutore: serve il nome, e i recapiti come quelli del paziente", () => {
    const e = validatePatient(v({ guardian: { ...guardianValues(null), phone: "abc", fiscalCode: "RSS" } }));
    expect(Object.keys(e).sort()).toEqual(["guardianFiscalCode", "guardianName", "guardianPhone"]);
    expect(isPatientDirty(base, v({ guardian: { ...guardianValues(null), name: "X" } }), null)).toBe(true);
  });

  it("niente dati da inviare se il modulo ha errori", () => {
    expect(toPatientInput(v({ firstName: "" }))).toBeNull();
    expect(toPatientInput(v({ birthDate: null }))).toBeNull();
  });
});

describe("isPatientDirty", () => {
  it("il codice fiscale compilato in automatico non è una modifica", () => {
    expect(isPatientDirty(base, v({ fiscalCode: "RSSMRA80E12H501I" }), "RSSMRA80E12H501I")).toBe(false);
    expect(isPatientDirty(base, v({ fiscalCode: "RSSMRA80E12H501X" }), "RSSMRA80E12H501I")).toBe(true);
  });

  it("ogni altro campo sì, luogo di nascita compreso", () => {
    expect(isPatientDirty(base, base, null)).toBe(false);
    expect(isPatientDirty(base, v({ email: "a@b.it" }), null)).toBe(true);
    expect(isPatientDirty(base, v({ birthPlace: { name: "Roma", code: "" } }), null)).toBe(true);
  });
});
