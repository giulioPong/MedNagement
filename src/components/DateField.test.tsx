import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { DateField } from "./DateField";

beforeEach(() => vi.useFakeTimers({ toFake: ["Date"], now: new Date(2026, 11, 19, 10) }));
afterEach(() => vi.useRealTimers());

function field(value = "", allowFuture = false) {
  const onChange = vi.fn();
  const user = userEvent.setup();
  render(<DateField id="d" label="Data" value={value} allowFuture={allowFuture} onChange={onChange} />);
  return { user, onChange, input: screen.getByLabelText("Data") as HTMLInputElement };
}
const calendar = () => screen.queryByRole("group", { name: "Calendario" });

it("cliccando il campo si apre il calendario; un giorno lo riempie e lo chiude", async () => {
  const { user, onChange, input } = field("2026-11-30");
  await user.click(input);
  await user.click(screen.getByRole("button", { name: "Mese dopo" }));
  expect((screen.getByRole("button", { name: "domenica 20 dicembre 2026" }) as HTMLButtonElement).disabled).toBe(true); // futuro
  await user.click(screen.getByRole("button", { name: "venerdì 18 dicembre 2026" }));
  expect(onChange).toHaveBeenLastCalledWith("2026-12-18");
  expect(input.value).toBe("18/12/2026");
  expect(calendar()).toBeNull();
  expect(document.activeElement).toBe(input);
});

it("si continua a scrivere con il calendario aperto, che segue la data", async () => {
  const { user, onChange, input } = field();
  await user.click(input);
  await user.keyboard("12051980");
  expect(onChange).toHaveBeenLastCalledWith("1980-05-12");
  expect((screen.getByLabelText("Anno") as HTMLSelectElement).value).toBe("1980");
  expect(screen.getByRole("button", { name: "lunedì 12 maggio 1980" }).getAttribute("aria-pressed")).toBe("true");
  await user.tab();
  expect(calendar()).toBeNull();
});

it("mese e anno dagli elenchi, per le date lontane", async () => {
  const { user, onChange, input } = field("2026-03-31");
  await user.click(input);
  await user.selectOptions(screen.getByLabelText("Anno"), "1968");
  await user.selectOptions(screen.getByLabelText("Mese"), "febbraio");
  await user.click(screen.getByRole("button", { name: "giovedì 29 febbraio 1968" }));
  expect(onChange).toHaveBeenLastCalledWith("1968-02-29");
});

it("da tastiera: freccia giù apre, le frecce scelgono, Esc chiude solo il calendario", async () => {
  const { user, onChange, input } = field("2026-12-31", true);
  const outer = vi.fn();
  document.addEventListener("keydown", outer);
  await user.tab();
  expect(calendar()).toBeNull(); // arrivare nel campo non lo apre
  await user.keyboard("{ArrowDown}");
  expect(document.activeElement?.getAttribute("aria-label")).toBe("giovedì 31 dicembre 2026");
  outer.mockClear();
  await user.keyboard("{Escape}");
  expect(outer.mock.calls.every(([e]) => (e as KeyboardEvent).defaultPrevented)).toBe(true);
  expect(calendar()).toBeNull();
  expect(document.activeElement).toBe(input);
  await user.keyboard("{ArrowDown}{ArrowRight}{PageDown}{Enter}");
  expect(onChange).toHaveBeenLastCalledWith("2027-02-01");
  document.removeEventListener("keydown", outer);
});
