// The frame's no-selection fallback never makes a synced reserved account test root the owner's profile.
import { expect, test } from "nsh/test";
import { bir } from "../bir";
import { createDemoTaxpayer, DEMO } from "../bir/testing";
import { app, boot } from "./app";
import { store } from "./store";

test("the no-selection fallback skips a reserved test root that sorts first", async () => {
  createDemoTaxpayer();
  bir.create_taxpayer({
    tin_root: "111-111-114",
    name: "AAA TEST TIN",
    taxpayer_type: "Individual",
    head_office: { rdo_code: "039", registered_address: "Quezon City", zip_code: "1100" },
  });
  store.bump();
  expect(bir.list_taxpayers()[0].tin_root).toBe("111111114");
  await boot(undefined, { testEnvironment: true, firstRun: false });
  expect(app.taxpayer()?.tin_root).toBe(DEMO.tin.slice(0, 9));
});
