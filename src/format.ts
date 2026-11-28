// Formati per l'interfaccia (italiano).

const dateFmt = new Intl.DateTimeFormat("it-IT", { day: "numeric", month: "long", year: "numeric" });

/** `1958-03-14` → `14 marzo 1958`. */
export function formatDate(iso: string): string {
  const [y, m, d] = iso.slice(0, 10).split("-").map(Number);
  if (!y || !m || !d) return iso;
  return dateFmt.format(new Date(y, m - 1, d));
}

/** Età compiuta a oggi. */
export function ageFrom(iso: string, today = new Date()): number | null {
  const [y, m, d] = iso.slice(0, 10).split("-").map(Number);
  if (!y || !m || !d) return null;
  let age = today.getFullYear() - y;
  if (today.getMonth() + 1 < m || (today.getMonth() + 1 === m && today.getDate() < d)) age--;
  return age;
}

export function formatAge(iso: string): string {
  const a = ageFrom(iso);
  if (a === null) return "";
  return a === 1 ? "1 anno" : `${a} anni`;
}

const sizeFmt = new Intl.NumberFormat("it-IT", { maximumFractionDigits: 1 });

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} byte`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${sizeFmt.format(v)} ${units[i]}`;
}
