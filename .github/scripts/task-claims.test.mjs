import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import { normalize, bodyId, parseRegister, decide } from "./task-claims.mjs";

const user = { type: "User", login: "contributor" };
const other = { type: "User", login: "second" };
const bot = { type: "Bot", login: "robot[bot]" };
const registerText = fs.readFileSync("tasks/TASKS.md", "utf8");
const liveRegister = parseRegister(registerText);
const register = new Map(liveRegister);
register.set("C01", "Available · not claimed");
register.set("C02", "Blocked · prerequisites");
register.set("R02", "Ready · published");
const body = id => "### Task ID\n\n" + id + "\n\n### Exact scope and planned result\n\nExample";
const issue = (number, id, changes = {}) => ({ number, body: body(id), user, state: "open", labels: [{ name: "status: ready" }], assignees: [], ...changes });
const claim = (live, id, who = user) => ({ action: "created", sender: who, comment: { user: who, body: "CLAIM " + id }, issue: live });
const reply = (live, id, all = [live], who = user) => decide("issue_comment", claim(live, id, who), live, all, register);
const opened = (live, all = [live]) => decide("issues", { action: "opened", sender: user, issue: live }, live, all, register);

test("real register contains stable structured task rows; fixture controls are independent of future status updates", () => {
  assert.ok(liveRegister.size > 0);
  const rows = registerText.split(/\r?\n/).filter(line => line.startsWith("| ["));
  const ids = rows.map(line => line.split("]")[0].slice(3));
  assert.equal(new Set(ids).size, ids.length);
  assert.deepEqual(new Set(liveRegister.keys()), new Set(ids));
  assert.ok(liveRegister.has("C04"));
  assert.ok(liveRegister.has("B54-U"));
  const lf = registerText.replace(/\r\n/g, "\n");
  assert.deepEqual(parseRegister(lf.replace(/\n/g, "\r\n")), parseRegister(lf));
  assert.ok([...liveRegister.keys()].every(id => normalize(id) === id));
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

test("legacy numbered closed issue warns rather than treating it as newly claimable", () => {
  const live = issue(31,"ignored",{body:"### Task ID / roadmap block\n\nNCK-70 / core form creation",state:"closed",labels:[{name:"status: done"}]});
  assert.match(reply(live,"NCK-70"),/closed or done/);
});
test("matching occupied task warns even if snapshot status is changed or entry is archived", () => {
  const stale = issue(39,"C01",{labels:[{name:"status: in progress"}]});
  assert.match(decide("issue_comment",claim(stale,"C01",other),stale,[stale],new Map()),/already claimed/);
  const parsed=parseRegister("| [C01](tasks/core.md#c01) | A | B | In progress · assigned |");
  assert.equal(parsed.get("C01"),"In progress · assigned");
});
test("untriaged duplicate cannot displace a maintainer-triaged canonical issue", () => {
  const untriaged=issue(39,"C01",{labels:[]});
  const triaged=issue(41,"C01",{labels:[{name:"status: in progress"}]});
  assert.match(reply(untriaged,"C01",[untriaged,triaged]),/canonical issue #41/);
  assert.match(reply(triaged,"C01",[untriaged,triaged]),/already claimed/);
});

test("new issue for a completed historical ID is warned even if no earlier issue exists", () => {
  const live=issue(39,"NCK-01",{labels:[]});
  assert.match(opened(live,[live]),/already completed/);
});
test("three-digit historical IDs remain completed and cannot be claimed again", () => {
  assert.equal(normalize("NCK-100"), "NCK-100");
  assert.equal(liveRegister.get("NCK-100"), "Done · accepted");
  assert.equal(bodyId(body("NCK-100")), "NCK-100");
  const live=issue(69,"NCK-100",{labels:[]});
  assert.match(opened(live,[live]),/already completed/);
});
test("new issue for blocked ID receives a prerequisite warning", () => {
  const live=issue(39,"C02",{labels:[]});
  assert.match(opened(live,[live]),/blocked by prerequisites/);
});
