// Testeur d'API : pas de secret enregistré. Lancer : npm test.
import assert from "node:assert/strict";
import { test } from "node:test";
import { scrub } from "./api.ts";

test("secrets retirés avant l'enregistrement", () => {
  const r = scrub({
    id: "1",
    name: "",
    method: "GET",
    url: "https://bob:s3cret@api.test/users?page=2",
    headers: [["Authorization", "Bearer abc"], ["X-Api-Key", "k"], ["Cookie", "sid=1"], ["Accept", "application/json"]],
    body: "",
    projectId: null,
  });
  assert.equal(r.url, "https://api.test/users?page=2");
  assert.deepEqual(r.headers, [["Authorization", ""], ["X-Api-Key", ""], ["Cookie", ""], ["Accept", "application/json"]]);
});
