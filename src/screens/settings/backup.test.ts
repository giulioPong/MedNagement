import { describe, expect, it } from "vitest";
import { formatRelative } from "../../format";
import { BACKUP_MAX_AGE_MS, backupVerdict } from "./StatusBlocks";

const NOW = Date.UTC(2026, 10, 29, 12, 0);
const HOUR = 3_600_000;

describe("backupVerdict", () => {
  it("verde solo con un backup riuscito recente", () => {
    expect(backupVerdict({ lastSnapshotMs: null, lastBackup: { atMs: NOW - 9 * HOUR, ok: true, warning: false, message: "OK" } }, NOW)).toBe("ok");
  });
  it("rosso se l'ultimo è fallito, anche se recente", () => {
    expect(backupVerdict({ lastSnapshotMs: null, lastBackup: { atMs: NOW - HOUR, ok: false, warning: false, message: "ERRORE" } }, NOW)).toBe("failed");
  });
  it("rosso se l'ultimo riuscito ha più di 48 ore", () => {
    const old = { atMs: NOW - BACKUP_MAX_AGE_MS - 60_000, ok: true, warning: false, message: "OK" };
    expect(backupVerdict({ lastSnapshotMs: null, lastBackup: old }, NOW)).toBe("stale");
    const justIn = { atMs: NOW - BACKUP_MAX_AGE_MS + 60_000, ok: true, warning: false, message: "OK" };
    expect(backupVerdict({ lastSnapshotMs: null, lastBackup: justIn }, NOW)).toBe("ok");
  });
  it("ambra se riuscito ma con documenti cambiati, rosso se intanto è troppo vecchio", () => {
    const warn = { atMs: NOW - HOUR, ok: true, warning: true, message: "ATTENZIONE" };
    expect(backupVerdict({ lastSnapshotMs: null, lastBackup: warn }, NOW)).toBe("warning");
    const oldWarn = { ...warn, atMs: NOW - BACKUP_MAX_AGE_MS - 60_000 };
    expect(backupVerdict({ lastSnapshotMs: null, lastBackup: oldWarn }, NOW)).toBe("stale");
  });
  it("avviso se non ne è mai girato uno", () => {
    expect(backupVerdict({ lastSnapshotMs: NOW, lastBackup: null }, NOW)).toBe("never");
  });
});

describe("formatRelative", () => {
  it("parla come una persona", () => {
    expect(formatRelative(NOW - 20_000, NOW)).toBe("adesso");
    expect(formatRelative(NOW - 60_000, NOW)).toBe("1 minuto fa");
    expect(formatRelative(NOW - 12 * 60_000, NOW)).toBe("12 minuti fa");
    expect(formatRelative(NOW - 3 * HOUR, NOW)).toBe("3 ore fa");
    expect(formatRelative(NOW - 26 * HOUR, NOW)).toBe("ieri");
    expect(formatRelative(NOW - 5 * 24 * HOUR, NOW)).toBe("5 giorni fa");
  });
});
