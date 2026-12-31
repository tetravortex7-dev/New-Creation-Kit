import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import { normalize, bodyId, parseRegister, decide } from "./task-claims.mjs";

const user = { type: "User", login: "contributor" };
const other = { type: "User", login: "second" };
const bot = { type: "Bot", login: "robot[bot]" };
const register = parseRegister(fs.readFileSync("TASKS.md", "utf8"));
const body = id => "### Task ID\n\n" + id + "\n\n### Exact scope and planned result\n\nExample";
const issue = (number, id, changes = {}) => ({ number, body: body(id), user, state: "open", labels: [{ name: "status: ready" }], assignees: [], ...changes });
const claim = (live, id, who = user) => ({ action: "created", sender: who, comment: { user: who, body: "CLAIM " + id }, issue: live });
const reply = (live, id, all = [live], who = user) => decide("issue_comment", claim(live, id, who), live, all, register);
const opened = (live, all = [live]) => decide("issues", { action: "opened", sender: user, issue: live }, live, all, register);

test("real register snapshot: 7 existing ready, 52 available, 303 blocked", () => {
  assert.equal(register.size, 362);
  assert.equal([...register.values()].filter(x=>x==="Ready · published").length,7);
  assert.equal([...register.values()].filter(x=>x==="Available · not claimed").length,52);
  assert.equal([...register.values()].filter(x=>x==="Blocked · prerequisites").length,303);
});
test("exact aliases only", () => {
  assert.equal(normalize("NCK-R07D"),"R07D");
  assert.equal(normalize("R07D"),"R07D");
  assert.equal(normalize("R07"),null);
  assert.equal(normalize("C01"),"C01");
  assert.equal(normalize("C01-extra"),null);
  assert.equal(normalize("r02"),null);
  assert.equal(bodyId(body("NCK-R02")),"R02");
  assert.equal(bodyId(body("C01")+"\n"+body("C02")),null);
});
test("two requests before maintainer action remain pending and assign nobody", () => {
  const live = issue(39,"C01");
  const original = structuredClone(live);
  assert.match(reply(live,"C01"),/pending maintainer confirmation/);
  assert.match(reply(live,"C01",[live],other),/pending maintainer confirmation/);
  assert.deepEqual(live,original);
  assert.equal(live.assignees.length,0);
});
test("after maintainer assignment, second request is warned", () => {
  const live = issue(39,"C01");
  assert.match(reply(live,"C01"),/pending/);
  const assigned = { ...live, labels:[{name:"status: in progress"}], assignees:[user] };
  assert.match(reply(assigned,"C01",[assigned],other),/already claimed/);
});
test("assigned despite ready warns", () => assert.match(reply(issue(39,"C01",{assignees:[user]}),"C01"),/already claimed/));
test("in progress despite no assignable owner warns", () => assert.match(reply(issue(39,"C01",{labels:[{name:"status: in progress"}]}),"C01"),/already claimed/));
test("closed warns", () => assert.match(reply(issue(39,"C01",{state:"closed"}),"C01"),/closed or done/));
test("done label warns", () => assert.match(reply(issue(39,"C01",{labels:[{name:"status: done"}]}),"C01"),/closed or done/));
test("untriaged available task is not Ready", () => assert.match(reply(issue(39,"C01",{labels:[]}),"C01"),/not Ready/));
test("blocked task isn't eligible even with ready label", () => assert.match(reply(issue(39,"C02"),"C02"),/not Ready/));
test("wrong ID warning on exact claim", () => assert.match(reply(issue(39,"C01"),"C02"),/does not match/));
test("canonical fixed issue aliases, regardless of old issue body", () => {
  const original = issue(32,"ignored");
  assert.match(reply(original,"NCK-R02"),/pending/);
  const duplicate = issue(40,"NCK-R02");
  assert.match(opened(duplicate,[duplicate,original]),/canonical issue #32/);
  assert.match(reply(duplicate,"R02",[duplicate,original]),/canonical issue #32/);
  assert.equal(opened(original,[original]),null);
});
test("earliest matching human issue is canonical even if closed; unrelated issues and PRs don't count", () => {
  const a = issue(40,"C01",{state:"closed"});
  const b = issue(41,"C01");
  const unrelated = issue(1,"C02");
  const pr = issue(2,"C01",{pull_request:{}});
  const auto = issue(3,"C01",{user:bot});
  assert.match(opened(b,[unrelated,pr,auto,b,a]),/canonical issue #40/);
  assert.equal(opened(a,[unrelated,pr,auto,b,a]),null);
  assert.equal(opened(issue(42,"B01-E"),[a,b,unrelated,pr]),null);
});
test("ordinary comments, PRs, bots and edited events ignored", () => {
  const live=issue(39,"C01");
  for(const text of ["claim C01","CLAIM C01\nPlease","I want CLAIM C01","CLAIM C01 ", "CLAIM C01\n"]) {
    const e=claim(live,"C01");
    e.comment.body=text;
    assert.equal(decide("issue_comment",e,live,[live],register),null);
  }
  assert.equal(reply({...live,pull_request:{}},"C01"),null);
  assert.equal(reply(live,"C01",[live],bot),null);
  assert.equal(decide("issue_comment",{...claim(live,"C01"),action:"edited"},live,[live],register),null);
  assert.equal(decide("issues",{action:"opened",sender:bot,issue:live},live,[live],register),null);
});
