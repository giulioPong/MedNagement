import { useId, useState, type KeyboardEvent, type ReactNode } from "react";
import { CATEGORY_TAGS, TOOTH_CONDITIONS, type CategoryTag, type PatientFilters } from "../api/types";
import { CONTACT_LABELS, NOT_SEEN_LABELS, RECALL_LABELS, filterTags, type FilterGroup } from "../filters";
import { CONDITION_LABELS } from "../teeth";
import { DateField } from "./DateField";

const GROUPS: { id: FilterGroup; label: string }[] = [
  { id: "visits", label: "Visite e richiami" },
  { id: "age", label: "Età" },
  { id: "teeth", label: "Denti e cure" },
  { id: "records", label: "Documenti e dati" },
];
const MAX_AGE = 130;

type FieldsProps = { filters: PatientFilters; onChange: (change: Partial<PatientFilters>) => void };

function Group(props: { title: string; hint?: string; children: ReactNode }) {
  const id = useId();
  return (
    <div role="group" aria-labelledby={id} className="filter-group">
      <h3 id={id}>{props.title}</h3>
      {props.hint && <p className="hint">{props.hint}</p>}
      <div className="filter-options">{props.children}</div>
    </div>
  );
}

/** Scelta che si accende con un clic e si spegne con un altro. */
function Toggle(props: { on: boolean; onClick: () => void; children: ReactNode }) {
  return (
    <button type="button" className={props.on ? "chip on" : "chip"} aria-pressed={props.on} onClick={props.onClick}>
      {props.children}
    </button>
  );
}

function VisitFields({ filters: f, onChange }: FieldsProps) {
  return (
    <>
      <Group title="Non viene da più di" hint="Conta le visite scritte nel diario clinico.">
        {NOT_SEEN_LABELS.map(([months, label]) => {
          const on = f.notSeenMonths === months;
          return (
            <Toggle key={months} on={on} onClick={() => onChange({ notSeenMonths: on ? null : months, neverVisited: false })}>
              {label}
            </Toggle>
          );
        })}
        <Toggle on={f.neverVisited} onClick={() => onChange({ neverVisited: !f.neverVisited, notSeenMonths: null })}>
          Nessuna visita registrata
        </Toggle>
      </Group>
      <Group title="Richiamo">
        {RECALL_LABELS.map(([r, label]) => {
          const on = f.recall === r;
          return (
            <Toggle key={r} on={on} onClick={() => onChange({ recall: on ? null : r })}>
              {label}
            </Toggle>
          );
        })}
      </Group>
      <Group title="Visite nel periodo">
        <VisitRange filters={f} onChange={onChange} />
      </Group>
    </>
  );
}

/** Finché le due date non stanno insieme il filtro resta spento, e si dice perché. */
function VisitRange({ filters, onChange }: FieldsProps) {
  const id = useId();
  // `null`: testo che non è ancora una data
  const [range, setRange] = useState<{ from: string | null; to: string | null }>({ from: filters.visitedFrom ?? "", to: filters.visitedTo ?? "" });
  const reversed = (r: typeof range) => !!r.from && !!r.to && r.from > r.to;

  function change(part: Partial<typeof range>) {
    const next = { ...range, ...part };
    setRange(next);
    const ok = !reversed(next) && next.from !== null && next.to !== null;
    onChange({ visitedFrom: (ok && next.from) || null, visitedTo: (ok && next.to) || null });
  }

  return (
    <>
      <DateField id={`${id}-from`} label="Dal" value={range.from ?? ""} onChange={(from) => change({ from })} />
      <DateField
        id={`${id}-to`}
        label="Al"
        value={range.to ?? ""}
        onChange={(to) => change({ to })}
        error={reversed(range) ? "Deve essere dopo la data iniziale." : null}
      />
    </>
  );
}

function AgeFields({ filters, onChange }: FieldsProps) {
  const id = useId();
  const [text, setText] = useState({ min: String(filters.ageMin ?? ""), max: String(filters.ageMax ?? "") });
  const problem = (t: typeof text) => {
    if (Number(t.min) > MAX_AGE || Number(t.max) > MAX_AGE) return `L'età può arrivare a ${MAX_AGE} anni.`;
    return t.min && t.max && Number(t.min) > Number(t.max) ? "La prima età deve essere la più bassa." : null;
  };
  const error = problem(text);

  function change(part: Partial<typeof text>) {
    const next = { ...text, ...part };
    setText(next);
    const value = (s: string) => (s === "" || problem(next) ? null : Number(s));
    onChange({ ageMin: value(next.min), ageMax: value(next.max) });
  }

  const field = (key: "min" | "max", label: string) => (
    <div className="field">
      <label htmlFor={`${id}-${key}`}>{label}</label>
      <input
        id={`${id}-${key}`}
        className="age-text"
        type="text"
        inputMode="numeric"
        autoComplete="off"
        maxLength={3}
        value={text[key]}
        onChange={(e) => change({ [key]: e.target.value.replace(/\D/g, "") })}
        aria-invalid={error ? true : undefined}
        aria-describedby={error ? `${id}-error` : undefined}
      />
    </div>
  );

  return (
    <Group title="Età in anni compiuti" hint="Basta anche uno solo dei due: per esempio da 65, o fino a 14.">
      {field("min", "Da")}
      {field("max", "A")}
      {error && (
        <p className="field-error" id={`${id}-error`} role="alert">
          {error}
        </p>
      )}
    </Group>
  );
}

function TeethFields({ filters: f, onChange }: FieldsProps) {
  return (
    <>
      <Group title="Cure da completare" hint="Almeno un dente con carie o da estrarre.">
        <Toggle on={f.teethToTreat} onClick={() => onChange({ teethToTreat: !f.teethToTreat })}>
          Denti da curare
        </Toggle>
      </Group>
      <Group title="Condizione nell'odontogramma">
        {TOOTH_CONDITIONS.map((c) => {
          const on = f.toothCondition === c;
          return (
            <Toggle key={c} on={on} onClick={() => onChange({ toothCondition: on ? null : c })}>
              {CONDITION_LABELS[c]}
            </Toggle>
          );
        })}
      </Group>
    </>
  );
}

function RecordFields({ filters: f, onChange }: FieldsProps) {
  return (
    <>
      <Group title="Informativa privacy">
        <Toggle on={f.privacyMissing} onClick={() => onChange({ privacyMissing: !f.privacyMissing })}>
          Non firmata
        </Toggle>
      </Group>
      <Group title="Recapiti mancanti" hint="Vale anche il recapito del genitore o tutore.">
        {CONTACT_LABELS.map(([m, label]) => {
          const on = f.missingContact === m;
          return (
            <Toggle key={m} on={on} onClick={() => onChange({ missingContact: on ? null : m })}>
              {label}
            </Toggle>
          );
        })}
      </Group>
      <Group title="Documenti per categoria">
        <select
          aria-label="Con o senza"
          value={f.documentMissing ? "without" : "with"}
          onChange={(e) => onChange({ documentMissing: e.target.value === "without" })}
        >
          <option value="with">Con</option>
          <option value="without">Senza</option>
        </select>
        <select
          aria-label="Categoria"
          value={f.documentCategory ?? ""}
          onChange={(e) => onChange({ documentCategory: (e.target.value || null) as CategoryTag | null })}
        >
          <option value="">Scegli la categoria</option>
          {CATEGORY_TAGS.map((c) => (
            <option key={c} value={c}>
              {c}
            </option>
          ))}
        </select>
      </Group>
    </>
  );
}

const FIELDS: Record<FilterGroup, (p: FieldsProps) => ReactNode> = {
  visits: VisitFields,
  age: AgeFields,
  teeth: TeethFields,
  records: RecordFields,
};

/** Pannello dei filtri: i sottomenù a sinistra, le scelte a destra. Ogni scelta vale subito. */
export function PatientFilterPanel(props: FieldsProps & { id: string; /** Cambia quando i filtri si tolgono da fuori: i campi ripartono. */ resetKey: number; onClose: () => void }) {
  const { filters, onChange } = props;
  const tags = filterTags(filters);
  // riaprendo il pannello si torna al sottomenù del primo filtro acceso
  const [group, setGroup] = useState<FilterGroup>(tags[0]?.group ?? "visits");
  const Fields = FIELDS[group];

  function menuKeys(e: KeyboardEvent<HTMLDivElement>) {
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const i = GROUPS.findIndex((g) => g.id === group);
    const next = GROUPS[(i + step + GROUPS.length) % GROUPS.length].id;
    setGroup(next);
    document.getElementById(`${props.id}-${next}`)?.focus();
  }

  return (
    <section
      id={props.id}
      className="filter-panel"
      aria-label="Filtri dei pazienti"
      onKeyDown={(e) => {
        // in un menu a tendina Esc chiude la tendina, non il pannello
        if (e.key === "Escape" && !(e.target instanceof HTMLSelectElement)) props.onClose();
      }}
    >
      <div className="filter-menu" role="tablist" aria-orientation="vertical" aria-label="Tipo di filtro" onKeyDown={menuKeys}>
        {GROUPS.map((g) => {
          const n = tags.filter((t) => t.group === g.id).length;
          return (
            <button
              key={g.id}
              id={`${props.id}-${g.id}`}
              type="button"
              role="tab"
              aria-selected={group === g.id}
              aria-controls={`${props.id}-fields`}
              aria-label={n > 0 ? `${g.label}, ${n === 1 ? "1 filtro acceso" : `${n} filtri accesi`}` : undefined}
              tabIndex={group === g.id ? 0 : -1}
              className={group === g.id ? "on" : undefined}
              onClick={() => setGroup(g.id)}
            >
              {g.label}
              {n > 0 && <span className="filter-count">{n}</span>}
            </button>
          );
        })}
      </div>
      <div className="filter-fields" role="tabpanel" id={`${props.id}-fields`} aria-labelledby={`${props.id}-${group}`}>
        <Fields key={props.resetKey} filters={filters} onChange={onChange} />
      </div>
    </section>
  );
}
