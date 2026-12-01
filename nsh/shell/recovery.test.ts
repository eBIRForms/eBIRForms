import { expect, test } from "nsh/test";
import { recoveredDatabaseMessage } from "./recovery";

test("the database recovery notice names the copy and says nothing was deleted", () => {
  const copy = "C:\\Data\\bir_data.db.corrupt-1.bak";
  const message = recoveredDatabaseMessage(copy);
  expect(message).toContain(copy);
  expect(message).toContain("could not be opened");
  expect(message).toContain("Nothing was deleted");
});
