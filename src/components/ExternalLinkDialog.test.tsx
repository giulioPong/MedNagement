import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { api, EVENTS } from "../api/commands";
import { mockEmit } from "../api/mock";
import { ExternalLinkDialog } from "./ExternalLinkDialog";

const URL_ = "https://example.com/referto?id=1";

it("un link esterno si apre solo con Prosegui", async () => {
  const open = vi.spyOn(api, "openExternalLink").mockResolvedValue(undefined);
  const user = userEvent.setup();
  render(<ExternalLinkDialog />);
  await waitFor(() => {
    act(() => mockEmit(EVENTS.externalLink, URL_));
    expect(screen.getByText("Stai per essere reindirizzato a questa pagina:")).toBeTruthy();
  });
  expect(screen.getByText(URL_)).toBeTruthy();
  await user.click(screen.getByRole("button", { name: "Annulla" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(open).not.toHaveBeenCalled();

  act(() => mockEmit(EVENTS.externalLink, URL_));
  await user.click(screen.getByRole("button", { name: "Prosegui" }));
  expect(open).toHaveBeenCalledWith(URL_);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});
