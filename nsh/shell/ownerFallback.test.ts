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

test("a client session starts on the first branch of its own root, not the owner-first taxpayer's", async () => {
  createDemoTaxpayer();
  if (!bir.list_taxpayers().some((t) => t.tin_root === "000111225")) {
    bir.create_taxpayer({
      tin_root: "000-111-225",
      name: "Zulu Trading Corp",
      taxpayer_type: "Corporation",
      head_office: { rdo_code: "039", registered_address: "Quezon City", zip_code: "1100" },
    });
  }
  await boot(undefined, { testEnvironment: true, firstRun: false });

  const mutableBir = bir as unknown as { list_taxpayers: typeof bir.list_taxpayers };
  const realListTaxpayers = bir.list_taxpayers;
  try {
    const rows = realListTaxpayers();
    const owner = rows.find((t) => t.tin_root === DEMO.tin.slice(0, 9));
    const client = rows.find((t) => t.tin_root === "000111225");
    expect(owner).toBeTruthy();
    expect(client).toBeTruthy();
    const moved = (branch: NonNullable<typeof owner>["branches"][number], code: string) => ({
      ...branch,
      tin: `${branch.tin_root}${code}`,
      tin_display: `${branch.tin_root.slice(0, 3)}-${branch.tin_root.slice(3, 6)}-${branch.tin_root.slice(6, 9)}-${code}`,
      code,
      is_head_office: code === "00000",
    });
    // The owner's first branch is 00001 and the client also has a 00001. Picking the
    // code from the owner-first row would land the client on that branch; her own first is 00000.
    const fakeOwner = { ...owner!, branches: [moved(owner!.branches[0], "00001")] };
    const fakeClient = {
      ...client!,
      branches: [client!.branches[0], moved(client!.branches[0], "00001")],
    };
    mutableBir.list_taxpayers = () => [fakeOwner, fakeClient];
    store.bump();

    expect(app.startSession({ kind: "taxpayer", root: "000111225" }, true)).toBe(true);
    expect(app.taxpayer()?.tin_root).toBe("000111225");
    expect(app.branch()?.code).toBe("00000");
  } finally {
    mutableBir.list_taxpayers = realListTaxpayers;
    store.bump();
  }
});
