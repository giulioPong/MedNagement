// Odontogramma: cosa si legge per un dente, visite non caricate, tastiera durante il salvataggio.

import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { api } from "../api/commands";
import type { ToothState } from "../api/types";
import { Odontogram } from "./Odontogram";

afterEach(() => {
  vi.restoreAllMocks();
});

function Chart(props: { initial?: ToothState[] }) {
  return <Odontogram patientId="p1" chart={props.initial ?? []} readOnly={false} docs={[]} onChartChange={() => {}} onOpenDocuments={() => {}} />;
}

it("un dente senza condizioni non è annunciato come sano", async () => {
  vi.spyOn(api, "listNotes").mockResolvedValue([]);
  render(<Chart initial={[{ tooth: 16, conditions: ["carie"] }]} />);
  expect(screen.getByRole("button", { name: "Dente 11: nessuna condizione registrata" })).toBeTruthy();
  expect(screen.getByRole("button", { name: /^Dente 16: / }).getAttribute("aria-label")).not.toMatch(/sano|nessuna/);
  expect(screen.queryByRole("button", { name: /sano/ })).toBeNull();
});

it("visite non caricate: lo dice con Riprova, non 'nessuna visita'", async () => {
  const list = vi.spyOn(api, "listNotes").mockRejectedValueOnce({ code: "IO", message: "Disco occupato." });
  const user = userEvent.setup();
  render(<Chart />);
  await user.click(screen.getByRole("button", { name: /^Dente 11: / }));
  expect((await screen.findByRole("alert")).textContent).toMatch(/Le visite non si sono caricate: Disco occupato\./);
  expect(screen.queryByText("Nessuna visita indica questo dente.")).toBeNull();
  list.mockResolvedValueOnce([]);
  await user.click(screen.getByRole("button", { name: "Riprova" }));
  expect(await screen.findByText("Nessuna visita indica questo dente.")).toBeTruthy();
});

it("durante il salvataggio il fuoco resta sulla casella, e un secondo cambio aspetta", async () => {
  vi.spyOn(api, "listNotes").mockResolvedValue([]);
  let done!: (c: string[]) => void;
  const set = vi.spyOn(api, "setTooth").mockImplementation(() => new Promise((r) => (done = r as (c: string[]) => void)));
  const user = userEvent.setup();
  render(<Chart />);
  await user.click(screen.getByRole("button", { name: /^Dente 11: / }));
  const group = screen.getByRole("group", { name: /Condizioni/ });
  const first = within(group).getAllByRole("checkbox")[0];
  first.focus();
  await user.keyboard(" ");
  expect(group.getAttribute("aria-busy")).toBe("true");
  expect(document.activeElement).toBe(first);
  await user.keyboard(" "); // ignorato finché il primo non finisce
  expect(set).toHaveBeenCalledTimes(1);
  await act(async () => done(["carie"]));
  expect(group.getAttribute("aria-busy")).toBe("false");
  expect(document.activeElement).toBe(first);
});
