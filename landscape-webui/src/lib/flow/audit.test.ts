import { expect, it } from "vitest";
import { unwrap_audit } from "./audit";

const audit = {
  flows: 2,
  unchecked_targets: 1,
  dangling: [
    {
      flow_id: 7,
      name: "audit-demo-absent",
      kind: "interface",
      label: "wan-ghost0",
      link_id: "00000000-0000-4000-8000-000000000007",
      reason: "iface_absent",
    },
  ],
};

it("unwraps the { data } envelope the backend actually returns", () => {
  expect(unwrap_audit({ data: audit })).toEqual(audit);
});

it("accepts a bare body so old and new shapes both render", () => {
  expect(unwrap_audit(audit)).toEqual(audit);
});

it("treats a missing body as no findings instead of throwing", () => {
  expect(unwrap_audit(null).dangling).toBeUndefined();
  expect(unwrap_audit(undefined)).toEqual({});
});
